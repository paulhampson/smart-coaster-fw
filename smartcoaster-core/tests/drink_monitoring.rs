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

//! CT-MON, in part: the drink monitor with a fake scale and flash. MON-02 to MON-04, MON-08, TGT-05, SET-10, NVM-03,
//! WGH-05.
//!
//! One test only, because the log, the settings channel and the time are shared through `static`s.

mod common;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use common::{
    LOG_RANGE, MemorySettings, RamFlash, SETTINGS_RANGE, SharedStorage, Storage, run_slowly,
    storage_after_restart, wait_ms,
};
use embassy_futures::select::select3;
use embassy_sync::pubsub::PubSubChannel;
use smartcoaster_core::application::messaging::{ApplicationChannel, ApplicationMessage};
use smartcoaster_core::drink_monitor::drink_monitoring::DrinkMonitoring;
use smartcoaster_core::drink_monitor::log_data::DrinkMonitorLogData;
use smartcoaster_core::drink_monitor::messaging::{
    DrinkMonitorChannel, DrinkMonitoringUpdate as Update, MonitoringStateSubstates as Substate,
};
use smartcoaster_core::hmi::screens::settings_menu::monitoring_options::MonitoringTargetPeriodOptions;
use smartcoaster_core::rtc::signal::RTC_TIME_UPDATE;
use smartcoaster_core::storage::historical::accessor::HistoricalLogAccessor;
use smartcoaster_core::storage::historical::manager::process_log_queues;
use smartcoaster_core::storage::historical::{
    DATA_BUFFER_SIZE, LogEncodeDecode, RetrievedLogEntry,
};
use smartcoaster_core::storage::settings::messaging::{
    SETTINGS_CHANNEL, SettingData, SettingsMessage,
};
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_core::storage::storage_manager::{StorageManager, StoredLogConfig};
use smartcoaster_core::weight::WeighingSystem;
use smartcoaster_test_macros::req;
use std::cell::{Cell, RefCell};

static STORAGE: SharedStorage = SharedStorage::new(Storage::new());
static UPDATES: DrinkMonitorChannel = PubSubChannel::new();
static APPLICATION: ApplicationChannel = PubSubChannel::new();

/// Longer than the monitor needs to notice a change and wait for a stable weight
const NOTICED_MS: u64 = 2000;

/// Gives the weight in grams that is on it, or an error
struct Scale(Cell<Result<f32, ()>>);

impl WeighingSystem for &Scale {
    type Error = ();

    async fn stabilize_measurements(&mut self) -> Result<(), ()> {
        unimplemented!("not used by the drink monitor")
    }

    async fn tare(&mut self) -> Result<(), ()> {
        unimplemented!("not used by the drink monitor")
    }

    async fn calibrate(&mut self, _: f32) -> Result<(), ()> {
        unimplemented!("not used by the drink monitor")
    }

    async fn get_instantaneous_weight_grams(&mut self) -> Result<f32, ()> {
        unimplemented!("not used by the drink monitor")
    }

    async fn get_reading(&mut self) -> Result<f32, ()> {
        self.0.get()
    }
}

fn log_config() -> StoredLogConfig {
    StoredLogConfig {
        storage_range: LOG_RANGE,
        allow_overwrite_old: true,
    }
}

fn time(day: u32, hour: u32) -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
    date.and_hms_opt(hour, 0, 0).unwrap()
}

/// Logs a drink as it would have been before the restart
async fn log_drink(at: NaiveDateTime, amount: f32) {
    RTC_TIME_UPDATE.sender().send(at);
    let target = MonitoringTargetPeriodOptions::Daily;
    let record = DrinkMonitorLogData::new(0.0, 0, target, 0.0, NaiveTime::default(), amount);
    let mut log = HistoricalLogAccessor::new(log_config());
    log.log_data(record).await;
    process_log_queues(&STORAGE).await;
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

/// The updates sent since the last time this was called
struct Sent(RefCell<Vec<Update>>);

impl Sent {
    fn take(&self) -> Vec<Update> {
        self.0.take()
    }
}

fn substates(updates: &[Update]) -> Vec<Substate> {
    let states = updates.iter().filter_map(|update| match update {
        Update::UpdateMonitoringSubstate(state) => Some(*state),
        _ => None,
    });
    states.collect()
}

#[track_caller]
fn assert_last(updates: &[Update], expected: Update) {
    let kind = core::mem::discriminant(&expected);
    let last = updates
        .iter()
        .rfind(|update| core::mem::discriminant(*update) == kind);
    assert_eq!(last, Some(&expected), "in {updates:?}");
}

#[test]
#[req(
    "MON-02", "MON-03", "MON-04", "MON-08", "TGT-05", "SET-10", "NVM-03", "WGH-05"
)]
fn drinks_are_counted_logged_and_restored() {
    let scale = Scale(Cell::new(Ok(0.0)));
    let settings = MemorySettings::with(&[
        (
            SettingsAccessorId::MonitoringTargetType,
            SettingValue::SmallUInt(0), // daily
        ),
        (
            SettingsAccessorId::MonitoringTargetDaily,
            SettingValue::UInt(2000),
        ),
        (
            SettingsAccessorId::MonitoringDailyTargetTime,
            SettingValue::Time(NaiveTime::from_hms_opt(20, 0, 0).unwrap()),
        ),
    ]);
    let sent = Sent(RefCell::default());

    run_slowly(async {
        let flash = RamFlash::new();
        STORAGE
            .lock()
            .await
            .initialise(flash.clone(), SETTINGS_RANGE)
            .await;
        log_drink(time(29, 22), 999.0).await; // yesterday
        log_drink(time(30, 8), 60.0).await;
        log_drink(time(30, 9), 40.0).await; // exactly one hour ago
        RTC_TIME_UPDATE.sender().send(time(30, 10));

        let log = HistoricalLogAccessor::new(log_config());
        let mut monitor = DrinkMonitoring::new(UPDATES.publisher().unwrap(), &scale, log);
        let run = monitor.run(APPLICATION.subscriber().unwrap(), &settings);
        let mut subscriber = UPDATES.subscriber().unwrap();
        let storage_task_and_receiver = async {
            let storage_task = async {
                loop {
                    wait_ms(200).await;
                    process_log_queues(&STORAGE).await;
                }
            };
            let receiver = async {
                loop {
                    let update = subscriber.next_message_pure().await;
                    sent.0.borrow_mut().push(update);
                }
            };
            embassy_futures::join::join(storage_task, receiver).await
        };
        let application = APPLICATION.publisher().unwrap();

        let script = async {
            // After a restart, today's drinks count and yesterday's do not
            wait_ms(5000).await;
            let updates = sent.take();
            assert_eq!(substates(&updates), []);
            assert_last(&updates, Update::TotalConsumed(100.0));
            assert_last(&updates, Update::LastHourConsumptionRate(40.0));
            assert_last(&updates, Update::DayAverageHourlyConsumptionRate(10.0));
            assert_last(&updates, Update::TargetConsumption(2000.0));
            assert_last(&updates, Update::TargetRate(190.0)); // 1900 ml in 10 hours

            // Less than 10 g is not a vessel
            scale.0.set(Ok(9.0));
            wait_ms(NOTICED_MS).await;
            // Nor is a knock that leaves less than 10 g behind
            scale.0.set(Ok(50.0));
            wait_ms(300).await;
            scale.0.set(Ok(8.0));
            wait_ms(NOTICED_MS).await;
            scale.0.set(Ok(0.0));
            wait_ms(NOTICED_MS).await;
            assert_eq!(substates(&sent.take()), []);

            scale.0.set(Ok(500.0));
            wait_ms(NOTICED_MS).await;
            let updates = sent.take();
            assert_eq!(substates(&updates), [Substate::VesselPlaced]);
            assert_last(&updates, Update::Consumption(0.0));

            scale.0.set(Ok(0.0));
            wait_ms(NOTICED_MS).await;
            assert_eq!(substates(&sent.take()), [Substate::VesselRemoved]);

            // 150 g lighter: a drink
            scale.0.set(Ok(350.0));
            wait_ms(NOTICED_MS).await;
            let updates = sent.take();
            assert_eq!(substates(&updates), [Substate::VesselPlaced]);
            assert_last(&updates, Update::Consumption(150.0));
            assert_last(&updates, Update::TotalConsumed(250.0));
            assert_last(&updates, Update::LastHourConsumptionRate(190.0));
            assert_last(&updates, Update::TargetRate(175.0)); // 1750 ml in 10 hours
            assert_eq!(drinks_in_flash(&flash).await, [999.0, 60.0, 40.0, 150.0]);

            // Heavier: a refill
            scale.0.set(Ok(0.0));
            wait_ms(NOTICED_MS).await;
            scale.0.set(Ok(600.0));
            wait_ms(NOTICED_MS).await;
            let updates = sent.take();
            assert_last(&updates, Update::Consumption(0.0));
            assert_last(&updates, Update::TotalConsumed(250.0));

            // New targets are used at once
            let change = |setting_id, value| {
                let data = SettingData { setting_id, value };
                SETTINGS_CHANNEL
                    .immediate_publisher()
                    .publish_immediate(SettingsMessage::Change(data));
            };
            change(
                SettingsAccessorId::MonitoringTargetDaily,
                SettingValue::UInt(1250),
            );
            wait_ms(NOTICED_MS).await;
            let updates = sent.take();
            assert_last(&updates, Update::TargetConsumption(1250.0));
            assert_last(&updates, Update::TargetRate(100.0));

            change(
                SettingsAccessorId::MonitoringDailyTargetTime,
                SettingValue::Time(NaiveTime::from_hms_opt(15, 0, 0).unwrap()),
            );
            wait_ms(NOTICED_MS).await;
            assert_last(&sent.take(), Update::TargetRate(200.0));

            application
                .publish(ApplicationMessage::ClearHistoricalConsumptionLog)
                .await;
            wait_ms(NOTICED_MS).await;
            let updates = sent.take();
            assert_last(&updates, Update::TotalConsumed(0.0));
            assert_last(&updates, Update::LastHourConsumptionRate(0.0));
            assert_eq!(drinks_in_flash(&flash).await, [0.0; 0]);

            scale.0.set(Err(()));
            wait_ms(NOTICED_MS).await;
            let message = "Scale reading failed. Restart device";
            assert_eq!(substates(&sent.take()), [Substate::Error(message)]);
        };
        select3(script, run, storage_task_and_receiver).await;
    });
}
