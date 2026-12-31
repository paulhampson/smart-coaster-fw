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

//! CT-STO, in part: the LEDs and settings while the storage task reads the log. NVM-05, SET-08.
//!
//! One test only, because the settings can be started only once in a program.

mod common;

use chrono::{NaiveDate, TimeDelta};
use common::leds::Ring;
use common::{
    RamFlash, SETTINGS_RANGE, SharedStorage, Storage, run_slowly, storage_after_restart, wait_ms,
};
use embassy_futures::select::{Either4, select4};
use embassy_sync::pubsub::PubSubChannel;
use smart_leds::RGB8;
use smartcoaster_core::application::application_state::ApplicationState;
use smartcoaster_core::application::led_manager::LedManager;
use smartcoaster_core::application::messaging::{
    ApplicationChannel, ApplicationData, ApplicationMessage,
};
use smartcoaster_core::drink_monitor::messaging::DrinkMonitorChannel;
use smartcoaster_core::led::led_controller::LedController;
use smartcoaster_core::rtc::signal::RTC_TIME_UPDATE;
use smartcoaster_core::storage::StoredDataValue;
use smartcoaster_core::storage::historical::accessor::HistoricalLogAccessor;
use smartcoaster_core::storage::historical::manager::process_log_queues;
use smartcoaster_core::storage::historical::messaging::{
    HistoricalLogChannel, HistoricalLogMessage,
};
use smartcoaster_core::storage::settings::accessor::{
    FlashSettingsAccessor, initialise_settings, process_save_queue,
};
use smartcoaster_core::storage::storage_manager::{StorageManager, StoredLogConfig};
use smartcoaster_test_macros::req;
use std::cell::Cell;

static STORAGE: SharedStorage = SharedStorage::new(Storage::new());
static READ_CHANNEL: HistoricalLogChannel = PubSubChannel::new();
static APPLICATION: ApplicationChannel = PubSubChannel::new();
static UPDATES: DrinkMonitorChannel = PubSubChannel::new();

const LED_BRIGHTNESS_KEY: u16 = 2;
const ENTRIES: usize = 60;

#[test]
#[req("NVM-05", "SET-08")]
fn leds_carry_on_and_brightness_changes_during_a_log_read() {
    run_slowly(async {
        let flash = RamFlash::new();
        STORAGE
            .lock()
            .await
            .initialise(flash.clone(), SETTINGS_RANGE)
            .await;
        initialise_settings(&STORAGE).await;

        let mut log = HistoricalLogAccessor::new(StoredLogConfig {
            storage_range: common::LOG_RANGE,
            allow_overwrite_old: true,
        });
        let date = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let start = date.and_hms_opt(9, 0, 0).unwrap();
        for n in 0..ENTRIES {
            RTC_TIME_UPDATE
                .sender()
                .send(start + TimeDelta::minutes(n as i64));
            log.log_simple_data(StoredDataValue::UInt(0)).await;
            process_log_queues(&STORAGE).await;
        }

        let ring = Ring::default();
        let settings = FlashSettingsAccessor;
        let controller = LedController::new(&ring, settings).await;
        let mut leds = LedManager::new(
            controller,
            APPLICATION.subscriber().unwrap(),
            UPDATES.subscriber().unwrap(),
        );
        let storage_task = async {
            loop {
                wait_ms(200).await;
                process_save_queue(&STORAGE).await;
                process_log_queues(&STORAGE).await;
            }
        };

        // A slow reader, so that the storage task is busy for 6 s
        let received = Cell::new(0);
        let reader = async {
            log.get_log_data_after_timestamp(start, &READ_CHANNEL).await;
            let mut subscriber = READ_CHANNEL.subscriber().unwrap();
            while let HistoricalLogMessage::Record(_) = subscriber.next_message_pure().await {
                received.set(received.get() + 1);
                wait_ms(100).await;
            }
            core::future::pending::<()>().await;
        };

        let script = async {
            let application = APPLICATION.publisher().unwrap();
            let state = ApplicationMessage::ApplicationStateUpdate(ApplicationState::Settings);
            application.publish(state).await;
            wait_ms(1000).await;
            assert!(received.get() > 0, "the read has not started");
            ring.0.take();
            wait_ms(1000).await;
            let frames = ring.0.take();
            assert!(
                (239..=241).contains(&frames.len()),
                "{} in 1 s",
                frames.len()
            );
            assert_ne!(frames[0][0], RGB8::default());

            let off = ApplicationData::LedBrightness(0);
            let off = ApplicationMessage::ApplicationDataUpdate(off);
            application.publish(off).await;
            wait_ms(100).await;
            let last = *ring.0.take().last().unwrap();
            assert_eq!(last, [RGB8::default(); 12]);
            assert!(received.get() < ENTRIES, "the read has ended");

            // The change is written once the read has ended
            wait_ms(6000).await;
            assert_eq!(received.get(), ENTRIES);
            let mut restarted = storage_after_restart(&flash).await;
            assert_eq!(
                restarted
                    .read_key_value_pair(LED_BRIGHTNESS_KEY)
                    .await
                    .unwrap(),
                Some(StoredDataValue::SmallUInt(0))
            );
        };
        let ended = select4(leds.run(), storage_task, reader, script).await;
        assert!(matches!(ended, Either4::Fourth(())), "a task stopped");
    });
}
