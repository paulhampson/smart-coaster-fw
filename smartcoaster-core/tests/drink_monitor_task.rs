// Copyright (C) 2026 Paul Hampson
//
// This program is free software: you can redistribute it and/or modify it under
// the terms of the GNU General Public License version 3 as  published by the
// Free Software Foundation.
//
// This program is distributed in the hope that it will be useful, but WITHOUT
// ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS
// FOR A PARTICULAR PURPOSE.  See the GNU General Public License for more
// details.
//
// You should have received a copy of the GNU General Public License along with
// this program.  If not, see <https://www.gnu.org/licenses/>.

//! CT-MON: the drink monitor over time, with a fake scale and flash. MON-01 to MON-05, MON-07 to MON-09, TGT-01, TGT-05,
//! NVM-03, WGH-05, DSP-17.
//!
//! Each test begins with `clean_start`, because the log, the settings channel and the time are shared through `static`s.

mod common;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use common::drink_monitor::{
    APPLICATION, NOTICED_MS, STORAGE, Scale, Sent, assert_last, clean_start, log_config,
    run_monitor, run_monitor_with_reader, run_monitor_with_storage, substates,
};
use common::{
    MemorySettings, RamFlash, SECTOR_SIZE, run_slowly, storage_after_restart, wait_ms, with_pauses,
};
use embassy_futures::select::{Either, select};
use smartcoaster_core::application::application_state::ApplicationState;
use smartcoaster_core::application::messaging::{ApplicationData, ApplicationMessage};
use smartcoaster_core::drink_monitor::log_data::DrinkMonitorLogData;
use smartcoaster_core::drink_monitor::messaging::{
    DrinkMonitoringUpdate as Update, MonitoringStateSubstates as Substate,
};
use smartcoaster_core::hmi::messaging::HmiMessage;
use smartcoaster_core::hmi::rotary_encoder::Direction;
use smartcoaster_core::hmi::screens::settings_menu::monitoring_options::MonitoringTargetPeriodOptions;
use smartcoaster_core::rtc::signal::RTC_TIME_UPDATE;
use smartcoaster_core::storage::historical::manager::{LOG_STORE, process_log_queues};
use smartcoaster_core::storage::historical::{
    DATA_BUFFER_SIZE, LogEncodeDecode, RetrievedLogEntry,
};
use smartcoaster_core::storage::settings::messaging::{
    SETTINGS_CHANNEL, SettingData, SettingsMessage,
};
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessor, SettingsAccessorId};
use smartcoaster_core::storage::storage_manager::StorageManager;
use smartcoaster_test_macros::req;
use std::cell::Cell;

/// Long enough for the monitor to start and send its first updates
const START_MS: u64 = 5000;
/// Longer than the time between two regular updates
const MINUTE_MS: u64 = 61_000;

fn time(day: u32, hour: u32, minute: u32, second: u32) -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
    date.and_hms_opt(hour, minute, second).unwrap()
}

fn morning() -> NaiveDateTime {
    time(30, 10, 0, 0)
}

/// A daily target of 2000 ml by 20:00, and an hourly target that is not in use
fn settings() -> MemorySettings {
    let target_time = NaiveTime::from_hms_opt(20, 0, 0).unwrap();
    MemorySettings::with(&[
        (
            SettingsAccessorId::MonitoringTargetType,
            SettingValue::SmallUInt(0),
        ),
        (
            SettingsAccessorId::MonitoringTargetDaily,
            SettingValue::UInt(2000),
        ),
        (
            SettingsAccessorId::MonitoringTargetHourly,
            SettingValue::UInt(125),
        ),
        (
            SettingsAccessorId::MonitoringDailyTargetTime,
            SettingValue::Time(target_time),
        ),
    ])
}

fn scale(grams: f32) -> Scale {
    Scale(Cell::new(Ok(grams)))
}

async fn put(scale: &Scale, grams: f32) {
    scale.0.set(Ok(grams));
    wait_ms(NOTICED_MS).await;
}

/// Runs the monitor from a clean start, with empty flash. The script begins once the first updates have been sent.
fn monitor(now: NaiveDateTime, scale: &Scale, sent: &Sent, script: impl Future<Output = ()>) {
    run_slowly(async {
        clean_start(&RamFlash::new(), now).await;
        run_monitor(scale, &settings(), sent, async {
            wait_ms(START_MS).await;
            sent.take();
            script.await;
        })
        .await;
    });
}

/// How many of `count` messages the application channel takes, when each has time to be read
async fn messages_taken(count: usize) -> usize {
    let application = APPLICATION.publisher().unwrap();
    let mut taken = 0;
    for _ in 0..count {
        let turn = HmiMessage::EncoderUpdate(Direction::Clockwise);
        if application
            .try_publish(ApplicationMessage::HmiInput(turn))
            .is_ok()
        {
            taken += 1;
        }
        wait_ms(100).await;
    }
    taken
}

/// Lets the weight change so often that it is never steady.
async fn shake(scale: &Scale, grams: f32) {
    loop {
        for weight in [grams, grams + 50.0] {
            scale.0.set(Ok(weight));
            wait_ms(130).await;
        }
    }
}

/// Every drink in flash, in order. Records with no drink are left out
async fn drinks_in_flash(flash: &RamFlash) -> Vec<f32> {
    let mut storage = storage_after_restart(flash).await;
    let mut buffer = [[0; DATA_BUFFER_SIZE]; 100];
    let config = log_config();
    let count = storage.get_log_items(&config, 0, 100, &mut buffer);
    let count = count.await.unwrap();
    assert!(count < 100, "there may be more");
    let entries = buffer[..count].iter().map(|bytes| {
        let entry = RetrievedLogEntry::from_buffer(bytes).unwrap();
        DrinkMonitorLogData::from_bytes(&entry.data)
            .unwrap()
            .get_last_consumption()
    });
    entries.filter(|amount| *amount != 0.0).collect()
}

#[test]
#[req("MON-01", "MON-02")]
fn only_a_change_of_more_than_10_g_is_a_vessel() {
    let (scale, sent) = (scale(0.0), Sent::default());
    monitor(morning(), &scale, &sent, async {
        put(&scale, 10.0).await;
        put(&scale, 0.0).await;
        assert_eq!(substates(&sent.take()), []);

        put(&scale, 10.5).await;
        assert_eq!(substates(&sent.take()), [Substate::VesselPlaced]);
        put(&scale, 0.5).await;
        put(&scale, 10.5).await;
        assert_eq!(substates(&sent.take()), []);

        put(&scale, 0.0).await;
        assert_eq!(substates(&sent.take()), [Substate::VesselRemoved]);
    });
}

#[test]
#[req("MON-02")]
fn a_vessel_counts_only_once_its_weight_is_steady() {
    let (scale, sent) = (scale(0.0), Sent::default());
    // Changes more often than once in four readings, so that any four in a row see both weights
    let swing = async |grams: f32| {
        for _ in 0..40 {
            scale.0.set(Ok(300.0));
            wait_ms(130).await;
            scale.0.set(Ok(300.0 + grams));
            wait_ms(130).await;
        }
    };
    monitor(morning(), &scale, &sent, async {
        swing(6.0).await;
        assert_eq!(substates(&sent.take()), []);
        swing(4.0).await;
        assert_eq!(substates(&sent.take()), [Substate::VesselPlaced]);
    });
}

#[test]
#[req("MON-03", "MON-04", "MON-07")]
fn drinks_add_up_and_refills_do_not() {
    let (scale, sent) = (scale(500.0), Sent::default());
    monitor(morning(), &scale, &sent, async {
        // Weight when put back, what was drunk, and the total
        let cycles = [
            (350.0, 150.0, 150.0),
            (350.0, 0.0, 150.0), // put back untouched
            (600.0, 0.0, 150.0), // refilled
            (580.0, 20.0, 170.0),
            (700.0, 0.0, 170.0), // refilled
            (200.0, 500.0, 670.0),
        ];
        for (grams, drink, total) in cycles {
            put(&scale, 0.0).await;
            put(&scale, grams).await;
            let updates = sent.take();
            assert_eq!(
                substates(&updates),
                [Substate::VesselRemoved, Substate::VesselPlaced]
            );
            assert_last(&updates, Update::Consumption(drink));
            assert_last(&updates, Update::TotalConsumed(total));
            assert_last(&updates, Update::LastHourConsumptionRate(total));
        }
    });
}

#[test]
#[req("MON-05")]
fn a_vessel_on_the_coaster_at_midnight_starts_a_new_total() {
    let (scale, sent) = (scale(500.0), Sent::default());
    monitor(time(30, 23, 58, 0), &scale, &sent, async {
        put(&scale, 0.0).await;
        put(&scale, 400.0).await;
        assert_last(&sent.take(), Update::TotalConsumed(100.0));

        RTC_TIME_UPDATE.sender().send(time(31, 0, 0, 0));
        wait_ms(MINUTE_MS).await;
        put(&scale, 0.0).await;
        put(&scale, 350.0).await;
        let updates = sent.take();
        assert_last(&updates, Update::Consumption(50.0));
        assert_last(&updates, Update::TotalConsumed(50.0));
        // Both drinks are in the last hour
        assert_last(&updates, Update::LastHourConsumptionRate(150.0));
    });
}

#[test]
#[req("MON-05")]
fn a_vessel_off_the_coaster_at_midnight_starts_a_new_total() {
    let (scale, sent) = (scale(500.0), Sent::default());
    monitor(time(30, 23, 58, 0), &scale, &sent, async {
        put(&scale, 0.0).await;
        put(&scale, 400.0).await;
        put(&scale, 0.0).await;
        RTC_TIME_UPDATE.sender().send(time(31, 0, 0, 0));
        wait_ms(MINUTE_MS).await;
        sent.take();

        // The weight from before midnight is still used
        put(&scale, 330.0).await;
        let updates = sent.take();
        assert_last(&updates, Update::Consumption(70.0));
        assert_last(&updates, Update::TotalConsumed(70.0));
    });
}

#[test]
#[req("MON-05")]
fn a_drink_just_after_midnight_is_in_the_new_total() {
    let (scale, sent) = (scale(500.0), Sent::default());
    monitor(time(30, 23, 59, 50), &scale, &sent, async {
        put(&scale, 0.0).await;
        RTC_TIME_UPDATE.sender().send(time(31, 0, 0, 5));
        put(&scale, 300.0).await;
        let updates = sent.take();
        assert_last(&updates, Update::Consumption(200.0));
        assert!(
            updates.contains(&Update::TotalConsumed(200.0)),
            "the drink is not in the total in {updates:?}"
        );
    });
}

#[test]
#[req("MON-02")]
fn a_vessel_lifted_as_a_message_arrives_is_noticed() {
    let (scale, sent) = (scale(500.0), Sent::default());
    monitor(morning(), &scale, &sent, async {
        // The scale is read every 200 ms, so try different moments between two readings
        const LIFTS: u64 = 10;
        let mut noticed = 0;
        for lift in 0..LIFTS {
            wait_ms(lift * 20).await;
            scale.0.set(Ok(0.0));
            wait_ms(1).await;
            // The monitor stops waiting for the scale to carry this out
            let opened = ApplicationMessage::ApplicationStateUpdate(ApplicationState::Monitoring);
            APPLICATION.publisher().unwrap().publish(opened).await;
            wait_ms(NOTICED_MS).await;
            if substates(&sent.take()) == [Substate::VesselRemoved] {
                noticed += 1;
            }
            put(&scale, 500.0).await;
            sent.take();
        }
        assert_eq!(noticed, LIFTS, "a change was missed");
    });
}

#[test]
#[req("SET-04", "MON-09")]
fn messages_are_read_while_the_weight_is_unsteady() {
    let (scale, sent) = (scale(500.0), Sent::default());
    monitor(morning(), &scale, &sent, async {
        let taken = select(messages_taken(40), shake(&scale, 300.0)).await;
        assert!(matches!(taken, Either::First(40)), "{taken:?}");
        assert_eq!(substates(&sent.take()), [], "the weight was steady");
        put(&scale, 0.0).await;
        put(&scale, 350.0).await;
        let updates = sent.take();
        assert_eq!(
            substates(&updates),
            [Substate::VesselRemoved, Substate::VesselPlaced]
        );
        assert_last(&updates, Update::TotalConsumed(150.0));
    });
}

/// Issue #128
#[test]
#[req("SET-04", "SET-10")]
fn messages_are_read_from_the_start_while_the_weight_is_unsteady() {
    run_slowly(async {
        let flash = RamFlash::new();
        clean_start(&flash, morning()).await;
        let (first, sent) = (scale(500.0), Sent::default());
        run_monitor(&first, &settings(), &sent, async {
            wait_ms(START_MS).await;
            put(&first, 0.0).await;
            put(&first, 350.0).await;
        })
        .await;

        for is_cleared in [false, true] {
            clean_start(&flash, morning() + TimeDelta::minutes(1)).await;
            let (scale, sent) = (scale(350.0), Sent::default());
            run_monitor(&scale, &settings(), &sent, async {
                let use_it = async {
                    if is_cleared {
                        let clear = ApplicationMessage::ClearHistoricalConsumptionLog;
                        APPLICATION.publisher().unwrap().publish_immediate(clear);
                    }
                    messages_taken(40).await
                };
                let taken = select(use_it, shake(&scale, 300.0)).await;
                assert!(matches!(taken, Either::First(40)), "{taken:?}");
                assert_eq!(sent.take(), [], "the weight was steady");

                put(&scale, 350.0).await;
                let total = if is_cleared { 0.0 } else { 150.0 };
                let updates = sent.take();
                assert_last(&updates, Update::TotalConsumed(total));
                assert_last(&updates, Update::LastHourConsumptionRate(total));
                assert_eq!(substates(&updates), []);
            })
            .await;
        }
    });
}

/// Saves a setting and tells the drink monitor, as the settings store does.
async fn change(settings: &MemorySettings, setting_id: SettingsAccessorId, value: SettingValue) {
    settings.save_setting(setting_id, value).await.unwrap();
    let data = SettingData { setting_id, value };
    let publisher = SETTINGS_CHANNEL.immediate_publisher();
    publisher.publish_immediate(SettingsMessage::Change(data));
}

/// Changes a setting while the weight is never steady, and then others, more than the settings channel holds.
async fn change_many_while_unsteady(
    settings: &MemorySettings,
    scale: &Scale,
    setting_id: SettingsAccessorId,
    value: SettingValue,
) {
    let changes = async {
        // Until the monitor waits for a steady weight
        wait_ms(1000).await;
        change(settings, setting_id, value).await;
        for brightness in 0..15 {
            let id = SettingsAccessorId::SystemLedBrightness;
            change(settings, id, SettingValue::SmallUInt(brightness)).await;
            wait_ms(100).await;
        }
    };
    select(changes, shake(scale, 300.0)).await;
}

#[test]
#[req("TGT-01", "TGT-05")]
fn no_target_is_missed_among_many_changes_while_the_weight_is_unsteady() {
    use SettingsAccessorId as Id;
    let three_pm = NaiveTime::from_hms_opt(15, 0, 0).unwrap();
    let cases = [
        // 3000 ml in 10 hours, 2000 ml in 5 hours, and the hourly target
        (Id::MonitoringTargetDaily, SettingValue::UInt(3000), 300.0),
        (
            Id::MonitoringDailyTargetTime,
            SettingValue::Time(three_pm),
            400.0,
        ),
        (Id::MonitoringTargetType, SettingValue::SmallUInt(1), 125.0),
    ];
    let mut missed = Vec::new();
    for (id, value, rate) in cases {
        let (scale, sent, settings) = (scale(500.0), Sent::default(), settings());
        run_slowly(async {
            clean_start(&RamFlash::new(), morning()).await;
            run_monitor(&scale, &settings, &sent, async {
                wait_ms(START_MS).await;
                assert_last(&sent.take(), Update::TargetRate(200.0));
                change_many_while_unsteady(&settings, &scale, id, value).await;
                put(&scale, 500.0).await;
                let updates = sent.take();
                let is_rate = |update: &&Update| matches!(update, Update::TargetRate(_));
                if updates.iter().rfind(is_rate) != Some(&Update::TargetRate(rate)) {
                    missed.push(id);
                }
            })
            .await;
        });
    }
    assert_eq!(missed, []);
}

#[test]
#[req("SET-15")]
fn the_empty_limit_is_not_missed_among_many_changes_while_the_weight_is_unsteady() {
    let (scale, sent, settings) = (scale(60.0), Sent::default(), settings());
    run_slowly(async {
        clean_start(&RamFlash::new(), morning()).await;
        run_monitor(&scale, &settings, &sent, async {
            wait_ms(START_MS).await;
            let limit = SettingsAccessorId::EmptyCoasterLimitGrams;
            change_many_while_unsteady(&settings, &scale, limit, SettingValue::UInt(45)).await;
            put(&scale, 60.0).await;
            // As in `the_empty_limit_can_be_changed`: 40 g is now an empty coaster
            put(&scale, 40.0).await;
            scale.0.set(Err(()));
            wait_ms(NOTICED_MS).await;
            sent.take();
            put(&scale, 25.0).await;
            assert_eq!(substates(&sent.take()), [Substate::VesselRemoved]);
        })
        .await;
    });
}

/// Test mode sends each weight that it shows, every 250 ms, to all the other tasks.
#[test]
#[req("MON-02", "MON-09")]
fn a_drink_is_counted_while_messages_keep_arriving() {
    let (scale, sent) = (scale(500.0), Sent::default());
    monitor(morning(), &scale, &sent, async {
        let application = APPLICATION.publisher().unwrap();
        for step in 0..60 {
            match step {
                20 => scale.0.set(Ok(0.0)),
                40 => scale.0.set(Ok(350.0)),
                _ => {}
            }
            let weight = ApplicationData::Weight(scale.0.get().unwrap());
            application.publish_immediate(ApplicationMessage::ApplicationDataUpdate(weight));
            wait_ms(250).await;
        }
        let updates = sent.take();
        assert_eq!(
            substates(&updates),
            [Substate::VesselRemoved, Substate::VesselPlaced]
        );
        assert_last(&updates, Update::TotalConsumed(150.0));
    });
}

#[test]
#[req("TGT-01", "TGT-05")]
fn target_type_can_be_changed_while_running() {
    let (scale, sent) = (scale(500.0), Sent::default());
    let choose = |target_type| {
        let data = SettingData {
            setting_id: SettingsAccessorId::MonitoringTargetType,
            value: SettingValue::SmallUInt(target_type),
        };
        let publisher = SETTINGS_CHANNEL.immediate_publisher();
        publisher.publish_immediate(SettingsMessage::Change(data));
    };
    monitor(morning(), &scale, &sent, async {
        choose(1);
        wait_ms(NOTICED_MS).await;
        let updates = sent.take();
        assert_last(
            &updates,
            Update::TargetMode(MonitoringTargetPeriodOptions::Hourly),
        );
        assert_last(&updates, Update::TargetRate(125.0));

        choose(0);
        wait_ms(NOTICED_MS).await;
        let updates = sent.take();
        assert_last(
            &updates,
            Update::TargetMode(MonitoringTargetPeriodOptions::Daily),
        );
        assert_last(&updates, Update::TargetConsumption(2000.0));
        assert_last(&updates, Update::TargetRate(200.0)); // 2000 ml in 10 hours
    });
}

#[test]
#[req("MON-03", "MON-08", "NVM-03")]
fn monitoring_carries_on_after_a_restart() {
    let (scale, sent) = (scale(500.0), Sent::default());
    let settings = settings();
    run_slowly(async {
        let flash = RamFlash::new();
        clean_start(&flash, morning()).await;
        run_monitor(&scale, &settings, &sent, async {
            wait_ms(START_MS).await;
            put(&scale, 0.0).await;
            put(&scale, 350.0).await;
        })
        .await;
        assert_last(&sent.take(), Update::TotalConsumed(150.0));

        clean_start(&flash, time(30, 11, 30, 0)).await;
        run_monitor(&scale, &settings, &sent, async {
            wait_ms(START_MS).await;
            let updates = sent.take();
            assert_eq!(substates(&updates), []);
            assert_last(&updates, Update::TotalConsumed(150.0));
            assert_last(&updates, Update::LastHourConsumptionRate(0.0));

            put(&scale, 0.0).await;
            put(&scale, 300.0).await;
            let updates = sent.take();
            assert_last(&updates, Update::Consumption(50.0));
            assert_last(&updates, Update::TotalConsumed(200.0));
        })
        .await;
        assert_eq!(drinks_in_flash(&flash).await, [150.0, 50.0]);
    });
}

#[test]
#[req("MON-09")]
fn a_slow_reader_gets_every_update() {
    let updates_with_pause = |pause_ms| {
        let (scale, sent) = (scale(500.0), Sent::default());
        run_slowly(async {
            clean_start(&RamFlash::new(), morning()).await;
            let script = async {
                wait_ms(15_000).await;
                for grams in [0.0, 400.0, 0.0, 250.0] {
                    scale.0.set(Ok(grams));
                    wait_ms(8_000).await;
                }
            };
            run_monitor_with_reader(&scale, &settings(), &sent, pause_ms, script).await;
        });
        sent.take()
    };
    let updates = updates_with_pause(500);
    assert_last(&updates, Update::TotalConsumed(250.0));
    assert_eq!(updates, updates_with_pause(0));
}

#[test]
#[req("MON-03", "NVM-03")]
fn drinks_are_counted_while_flash_writes_fail() {
    let (scale, sent) = (scale(500.0), Sent::default());
    run_slowly(async {
        let flash = RamFlash::new();
        clean_start(&flash, morning()).await;
        run_monitor(&scale, &settings(), &sent, async {
            wait_ms(START_MS).await;
            flash.set_writes_fail(true);
            put(&scale, 0.0).await;
            put(&scale, 400.0).await;
            assert_last(&sent.take(), Update::TotalConsumed(100.0));
            wait_ms(5 * MINUTE_MS).await;

            // Once the flash works again, drinks are logged again
            flash.set_writes_fail(false);
            put(&scale, 0.0).await;
            put(&scale, 370.0).await;
            assert_last(&sent.take(), Update::TotalConsumed(130.0));
        })
        .await;
        assert_eq!(drinks_in_flash(&flash).await, [30.0]);
    });
}

const SCALE_ERROR: Substate = Substate::Error("Scale reading failed. Restart device");

#[test]
#[req("WGH-05")]
fn messages_are_read_after_a_scale_error() {
    let (scale, sent) = (scale(500.0), Sent::default());
    monitor(morning(), &scale, &sent, async {
        scale.0.set(Err(()));
        wait_ms(NOTICED_MS).await;
        assert_eq!(substates(&sent.take()), [SCALE_ERROR]);
        assert_eq!(messages_taken(40).await, 40);
    });
}

#[test]
#[req("WGH-05")]
fn messages_are_read_after_a_scale_error_while_settling() {
    let (scale, sent) = (scale(500.0), Sent::default());
    monitor(morning(), &scale, &sent, async {
        scale.0.set(Ok(0.0));
        wait_ms(300).await;
        scale.0.set(Err(()));
        wait_ms(NOTICED_MS).await;
        assert_eq!(substates(&sent.take()), [SCALE_ERROR]);
        assert_eq!(messages_taken(40).await, 40);
    });
}

#[test]
#[req("WGH-05")]
fn messages_are_read_after_a_scale_error_at_the_start() {
    let (scale, sent) = (Scale(Cell::new(Err(()))), Sent::default());
    run_slowly(async {
        clean_start(&RamFlash::new(), morning()).await;
        run_monitor(&scale, &settings(), &sent, async {
            wait_ms(START_MS).await;
            assert_eq!(substates(&sent.take()), [SCALE_ERROR]);
            assert_eq!(messages_taken(40).await, 40);

            // The first weight after the error is not a vessel being placed
            put(&scale, 500.0).await;
            assert_eq!(substates(&sent.take()), []);
            put(&scale, 0.0).await;
            put(&scale, 350.0).await;
            let updates = sent.take();
            assert_eq!(
                substates(&updates),
                [Substate::VesselRemoved, Substate::VesselPlaced]
            );
            assert_last(&updates, Update::TotalConsumed(150.0));
        })
        .await;
    });
}

#[test]
#[req("WGH-05", "MON-03")]
fn a_drink_is_counted_after_a_scale_error_while_settling() {
    let (scale, sent) = (scale(500.0), Sent::default());
    monitor(morning(), &scale, &sent, async {
        put(&scale, 0.0).await;
        sent.take();
        scale.0.set(Ok(350.0));
        wait_ms(300).await;
        scale.0.set(Err(()));
        wait_ms(NOTICED_MS).await;
        assert_eq!(substates(&sent.take()), [SCALE_ERROR]);

        put(&scale, 350.0).await;
        let updates = sent.take();
        assert_eq!(substates(&updates), [Substate::VesselPlaced]);
        assert_last(&updates, Update::TotalConsumed(150.0));
    });
}

/// What is sent once the scale works again, after a fault during which its weight changed
fn after_a_fault(before: &[f32], after: f32) -> Vec<Update> {
    let (scale, sent) = (scale(before[0]), Sent::default());
    let mut updates = Vec::new();
    monitor(morning(), &scale, &sent, async {
        for grams in &before[1..] {
            put(&scale, *grams).await;
        }
        scale.0.set(Err(()));
        wait_ms(NOTICED_MS).await;
        sent.take();
        put(&scale, after).await;
        updates = sent.take();
    });
    updates
}

#[test]
#[req("WGH-05", "MON-03")]
fn a_drink_taken_during_a_scale_fault_is_counted() {
    // With and without a vessel that has been lifted before
    for before in [&[500.0][..], &[500.0, 0.0, 500.0]] {
        let updates = after_a_fault(before, 350.0);
        assert_eq!(substates(&updates), [Substate::VesselPlaced]);
        assert_last(&updates, Update::Consumption(150.0));
        assert_last(&updates, Update::TotalConsumed(150.0));
    }
}

/// The weight after a spoon is lifted out must not be taken for the empty coaster.
#[test]
#[req("WGH-05", "MON-03")]
fn a_drink_during_a_scale_fault_is_counted_after_a_spoon_is_lifted_out() {
    let updates = after_a_fault(&[500.0, 470.0], 320.0);
    assert_eq!(substates(&updates), [Substate::VesselPlaced]);
    // From the weight when the vessel was placed, so with the spoon, as without a fault
    assert_last(&updates, Update::TotalConsumed(180.0));
}

#[test]
#[req("SET-15")]
fn the_empty_limit_can_be_changed() {
    let limit = SettingsAccessorId::EmptyCoasterLimitGrams;
    // Something is taken out of a light cup, leaving 40 g, which is then drunk from during a fault. The stored limit,
    // the limit chosen while running, and whether the 40 g are taken for the empty coaster
    let cases = [
        (None, None, false),
        (Some(45), None, true),
        (None, Some(45), true),
        (Some(45), Some(30), false),
    ];
    for (stored, chosen, is_empty) in cases {
        let (scale, sent) = (scale(60.0), Sent::default());
        let settings = settings();
        run_slowly(async {
            if let Some(grams) = stored {
                let value = SettingValue::UInt(grams);
                (&settings).save_setting(limit, value).await.unwrap();
            }
            clean_start(&RamFlash::new(), morning()).await;
            run_monitor(&scale, &settings, &sent, async {
                wait_ms(START_MS).await;
                if let Some(grams) = chosen {
                    let data = SettingData {
                        setting_id: limit,
                        value: SettingValue::UInt(grams),
                    };
                    let publisher = SETTINGS_CHANNEL.immediate_publisher();
                    publisher.publish_immediate(SettingsMessage::Change(data));
                    wait_ms(NOTICED_MS).await;
                }
                put(&scale, 40.0).await;
                scale.0.set(Err(()));
                wait_ms(NOTICED_MS).await;
                sent.take();
                put(&scale, 25.0).await;
                let expected = match is_empty {
                    true => Substate::VesselRemoved,
                    false => Substate::VesselPlaced,
                };
                assert_eq!(substates(&sent.take()), [expected], "{stored:?} {chosen:?}");
            })
            .await;
        });
    }
}

#[test]
#[req("WGH-05", "MON-02")]
fn a_vessel_lifted_during_a_scale_fault_is_not_a_drink() {
    // The empty coaster reads 0 g, or has drifted
    for (before, empty) in [(&[500.0][..], 0.0), (&[500.0, 15.0, 500.0], 18.0)] {
        let updates = after_a_fault(before, empty);
        assert_eq!(substates(&updates), [Substate::VesselRemoved]);
        assert!(!updates.iter().any(|u| matches!(u, Update::Consumption(_))));
    }
}

#[test]
#[req("WGH-05", "MON-02")]
fn a_past_scale_fault_does_not_change_what_a_lift_means() {
    let (scale, sent) = (scale(500.0), Sent::default());
    monitor(morning(), &scale, &sent, async {
        scale.0.set(Err(()));
        wait_ms(NOTICED_MS).await;
        put(&scale, 500.0).await;
        sent.take();
        // As without a fault, any loss of weight is a vessel being removed
        put(&scale, 350.0).await;
        assert_eq!(substates(&sent.take()), [Substate::VesselRemoved]);
    });
}

fn warnings(updates: &[Update]) -> Vec<bool> {
    let warnings = updates.iter().filter_map(|update| match update {
        Update::ScaleWarning(on) => Some(*on),
        _ => None,
    });
    warnings.collect()
}

#[test]
#[req("DSP-17")]
fn the_scale_warning_stays_until_a_vessel_is_placed_normally() {
    let (scale, sent) = (scale(500.0), Sent::default());
    monitor(morning(), &scale, &sent, async {
        for _ in 0..2 {
            scale.0.set(Err(()));
            wait_ms(NOTICED_MS).await;
            assert_eq!(warnings(&sent.take()), [true]);

            // The first weight after the error, which counts a drink, and a second error change nothing
            put(&scale, 350.0).await;
            scale.0.set(Err(()));
            wait_ms(NOTICED_MS).await;
            put(&scale, 350.0).await;
            put(&scale, 0.0).await;
            wait_ms(MINUTE_MS).await;
            assert_eq!(warnings(&sent.take()), []);

            put(&scale, 500.0).await;
            assert_eq!(warnings(&sent.take()), [false]);
        }
        put(&scale, 0.0).await;
        put(&scale, 500.0).await;
        assert_eq!(warnings(&sent.take()), []);
    });
}

#[test]
#[req("WGH-05")]
fn each_scale_error_is_sent_once() {
    let (scale, sent) = (scale(500.0), Sent::default());
    monitor(morning(), &scale, &sent, async {
        for _ in 0..2 {
            scale.0.set(Err(()));
            wait_ms(NOTICED_MS).await;
            assert_eq!(messages_taken(10).await, 10);
            assert_eq!(substates(&sent.take()), [SCALE_ERROR]);
            put(&scale, 500.0).await;
        }
    });
}

#[test]
#[req("MON-05", "MON-08")]
fn a_drink_logged_as_midnight_passes_stays_in_the_old_day() {
    let (scale, sent) = (scale(500.0), Sent::default());
    run_slowly(async {
        let flash = RamFlash::new();
        clean_start(&flash, time(30, 23, 59, 50)).await;
        run_monitor(&scale, &settings(), &sent, async {
            wait_ms(START_MS).await;
            put(&scale, 0.0).await;
            // The storage task keeps the log to itself like this while it uses the flash
            let log = LOG_STORE.lock().await;
            put(&scale, 350.0).await;
            RTC_TIME_UPDATE.sender().send(time(31, 0, 0, 0));
            drop(log);
            wait_ms(NOTICED_MS).await;
        })
        .await;
        assert_last(&sent.take(), Update::TotalConsumed(150.0));
        assert_eq!(drinks_in_flash(&flash).await, [150.0]);

        clean_start(&flash, time(31, 0, 0, 30)).await;
        run_monitor(&scale, &settings(), &sent, async {
            wait_ms(START_MS).await;
            assert_last(&sent.take(), Update::TotalConsumed(0.0));
        })
        .await;
    });
}

/// Drinks of 150 ml, and restarts after the clock was set by hand from `before` to `after`.
async fn restart_after_clock_change(before: NaiveDateTime, after: NaiveDateTime) -> Vec<Update> {
    let (scale, sent) = (scale(500.0), Sent::default());
    let flash = RamFlash::new();
    clean_start(&flash, before).await;
    run_monitor(&scale, &settings(), &sent, async {
        wait_ms(START_MS).await;
        put(&scale, 0.0).await;
        put(&scale, 350.0).await;
        RTC_TIME_UPDATE.sender().send(after);
        wait_ms(MINUTE_MS).await;
    })
    .await;
    assert_last(&sent.take(), Update::TotalConsumed(150.0));

    clean_start(&flash, after + TimeDelta::minutes(5)).await;
    let script = wait_ms(START_MS);
    run_monitor(&scale, &settings(), &sent, script).await;
    sent.take()
}

/// The drink is an hour ahead of the clock after a change back, as in autumn.
#[test]
#[req("MON-07", "MON-08")]
fn drinks_count_after_a_change_for_daylight_saving_time_and_a_restart() {
    run_slowly(async {
        let back = restart_after_clock_change(time(30, 14, 0, 0), time(30, 13, 5, 0)).await;
        assert_last(&back, Update::TotalConsumed(150.0));
        assert_last(&back, Update::LastHourConsumptionRate(150.0));

        let forward = restart_after_clock_change(time(30, 13, 0, 0), time(30, 14, 5, 0)).await;
        assert_last(&forward, Update::TotalConsumed(150.0));
    });
}

/// The records stay in the log for weeks, so they must not count in all that time.
#[test]
#[req("MON-07", "MON-08")]
fn drinks_logged_while_the_clock_was_ahead_do_not_count_after_a_restart() {
    let (scale, sent) = (scale(500.0), Sent::default());
    run_slowly(async {
        let flash = RamFlash::new();
        let ahead = NaiveDate::from_ymd_opt(2027, 5, 1).unwrap();
        clean_start(&flash, ahead.and_hms_opt(10, 0, 0).unwrap()).await;
        run_monitor(&scale, &settings(), &sent, async {
            wait_ms(START_MS).await;
            put(&scale, 0.0).await;
            put(&scale, 350.0).await;
            RTC_TIME_UPDATE.sender().send(morning());
            wait_ms(MINUTE_MS).await;
            put(&scale, 0.0).await;
            put(&scale, 320.0).await;
        })
        .await;
        assert_last(&sent.take(), Update::TotalConsumed(30.0));

        clean_start(&flash, time(30, 10, 5, 0)).await;
        run_monitor(&scale, &settings(), &sent, async {
            wait_ms(START_MS).await;
            let updates = sent.take();
            assert_last(&updates, Update::TotalConsumed(30.0));
            assert_last(&updates, Update::LastHourConsumptionRate(30.0));
        })
        .await;
    });
}

/// A computer that sends the time will correct the clock by a few seconds, in either direction.
#[test]
#[req("MON-07", "MON-08")]
fn drinks_count_after_the_clock_is_corrected_by_a_few_seconds_and_a_restart() {
    run_slowly(async {
        let before = time(30, 14, 0, 0);
        for seconds in [-30, -5, -1, 1, 5, 30] {
            let after = before + TimeDelta::seconds(20 + seconds);
            let updates = restart_after_clock_change(before, after).await;
            assert_last(&updates, Update::TotalConsumed(150.0));
            assert_last(&updates, Update::LastHourConsumptionRate(150.0));
        }
    });
}

/// The last hour is read from the log each minute, and the record of the drink has to wait until the log is cleared.
#[test]
#[req("MON-07", "SET-10")]
fn a_drink_while_the_log_is_cleared_stays_in_the_last_hour() {
    let (scale, sent) = (scale(500.0), Sent::default());
    let pause_ms = Cell::new(1);
    run_slowly(async {
        let flash = RamFlash::new();
        clean_start(&flash, morning()).await;
        let sectors = log_config().storage_range.len() / SECTOR_SIZE;
        for _ in 0..sectors * 100 {
            let mut storage = STORAGE.lock().await;
            let written = storage.write_log_data(&log_config(), &[0; 40]).await;
            written.unwrap();
        }
        let storage_task = async {
            loop {
                wait_ms(200).await;
                process_log_queues(&STORAGE).await;
            }
        };
        let script = async {
            wait_ms(START_MS).await;
            let erased = flash.erases();
            let clear = ApplicationMessage::ClearHistoricalConsumptionLog;
            APPLICATION.publisher().unwrap().publish(clear).await;
            while flash.erases() == erased {
                wait_ms(1).await;
            }
            pause_ms.set(15_000);
            put(&scale, 0.0).await;
            put(&scale, 350.0).await;
            let updates = sent.take();
            assert_last(&updates, Update::LastHourConsumptionRate(150.0));

            // The next one comes from the update of each minute
            let is_last_hour =
                |update: &Update| matches!(update, Update::LastHourConsumptionRate(_));
            while !sent.0.borrow().iter().any(is_last_hour) {
                wait_ms(10).await;
            }
            assert!(flash.erases() < erased + sectors, "the clear was over");
            assert_last(&sent.take(), Update::LastHourConsumptionRate(150.0));
        };
        let storage_task = with_pauses(&pause_ms, storage_task);
        run_monitor_with_storage(&scale, &settings(), &sent, 0, storage_task, script).await;
    });
}
