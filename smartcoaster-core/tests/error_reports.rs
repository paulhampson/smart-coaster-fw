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

//! CT-STO, in part: storage and a display that fail are reported to the error log. NVM-08.
//!
//! The error log is a `static`, so each test begins with `clean_start`, inside `run_slowly`.

mod common;

use common::errors::{clean_start, logged, noon, run_with};
use common::{MemorySettings, RamFlash, SETTINGS_RANGE, SharedStorage, Storage};
use common::{leak, run_slowly, wait_ms};
use embassy_futures::select::select;
use embassy_sync::pubsub::PubSubChannel;
use sh1106::displayrotation::DisplayRotation;
use sh1106::displaysize::DisplaySize;
use sh1106::interface::DisplayInterface;
use sh1106::mode::GraphicsMode;
use sh1106::mode::displaymode::DisplayModeTrait;
use sh1106::properties::DisplayProperties;
use smartcoaster_core::application::messaging::ApplicationChannel;
use smartcoaster_core::hmi::display::DisplayManager;
use smartcoaster_core::hmi::messaging::UiActionChannel;
use smartcoaster_core::rtc::signal::RTC_TIME_UPDATE;
use smartcoaster_core::storage::StoredDataValue;
use smartcoaster_core::storage::error_log::{ERROR_LOG, ErrorKind};
use smartcoaster_core::storage::historical::accessor::HistoricalLogAccessor;
use smartcoaster_core::storage::historical::manager::process_log_queues;
use smartcoaster_core::storage::historical::messaging::HistoricalLogChannel;
use smartcoaster_core::storage::settings::accessor::{
    FlashSettingsAccessor, initialise_settings, process_save_queue,
};
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessor, SettingsAccessorId};
use smartcoaster_core::storage::storage_manager::StoredLogConfig;
use smartcoaster_test_macros::req;
use std::cell::Cell;

struct Panel<'a>(&'a Cell<bool>);

impl Panel<'_> {
    fn result(&self) -> Result<(), &'static str> {
        if self.0.get() {
            Err("no answer")
        } else {
            Ok(())
        }
    }
}

impl DisplayInterface for Panel<'_> {
    type Error = &'static str;

    fn init(&mut self) -> Result<(), Self::Error> {
        self.result()
    }

    fn send_commands(&mut self, _: &[u8]) -> Result<(), Self::Error> {
        self.result()
    }

    fn send_data(&mut self, _: &[u8]) -> Result<(), Self::Error> {
        self.result()
    }
}

#[test]
#[req("NVM-08")]
fn a_display_that_does_not_answer() {
    run_slowly(async {
        clean_start();
        let application: &ApplicationChannel = leak(PubSubChannel::new());
        let requests: &UiActionChannel = leak(PubSubChannel::new());
        let is_broken = Cell::new(true);
        let display = GraphicsMode::new(DisplayProperties::new(
            Panel(&is_broken),
            DisplaySize::Display128x64,
            DisplayRotation::Rotate0,
        ));
        let settings = &MemorySettings::default();
        let mut task = DisplayManager::new(
            display,
            application.subscriber().unwrap(),
            requests.publisher().unwrap(),
            &settings,
            leak(common::screens::BUILD_INFO),
        )
        .await;
        assert_eq!(logged(), [(ErrorKind::DisplayNotAnswering, 1, None)]);
        run_with(task.run(), async {
            wait_ms(5000).await;
            assert_eq!(logged(), [(ErrorKind::DisplayNotAnswering, 1, None)]);
            is_broken.set(false);
            wait_ms(500).await;
            assert_eq!(logged(), [(ErrorKind::DisplayNotAnswering, 1, Some(5))]);
            is_broken.set(true);
            wait_ms(500).await;
            assert_eq!(logged(), [(ErrorKind::DisplayNotAnswering, 2, None)]);
        })
        .await;
    });
}

#[test]
#[req("NVM-08")]
fn a_setting_or_a_drink_that_cannot_be_stored_and_a_log_that_cannot_be_read() {
    run_slowly(async {
        RTC_TIME_UPDATE.sender().send(noon());
        clean_start();
        let flash = RamFlash::new();
        let mut storage = Storage::new();
        storage.initialise(flash.clone(), SETTINGS_RANGE).await;
        let storage = SharedStorage::new(storage);
        initialise_settings(&storage).await;
        let layout = SettingsAccessorId::MonitoringDisplayIndex;
        let save = async |value| {
            let value = SettingValue::SmallUInt(value);
            FlashSettingsAccessor
                .save_setting(layout, value)
                .await
                .unwrap();
            process_save_queue(&storage).await;
        };
        let mut log = HistoricalLogAccessor::new(StoredLogConfig {
            storage_range: common::LOG_RANGE,
            allow_overwrite_old: true,
        });
        let channel: &HistoricalLogChannel = leak(PubSubChannel::new());
        let mut replies = channel.subscriber().unwrap();

        save(1).await;
        log.log_simple_data(StoredDataValue::UInt(1)).await;
        log.get_log_data_after_timestamp(noon(), channel).await;
        let read_all = async {
            loop {
                replies.next_message_pure().await;
            }
        };
        select(process_log_queues(&storage), read_all).await;
        assert_eq!(logged(), []);

        flash.set_writes_fail(true);
        save(2).await;
        assert_eq!(logged(), [(ErrorKind::SettingNotSaved, 1, Some(0))]);

        ERROR_LOG.clear();
        log.log_simple_data(StoredDataValue::UInt(2)).await;
        process_log_queues(&storage).await;
        assert_eq!(logged(), [(ErrorKind::DrinkLogNotWritten, 1, Some(0))]);
        flash.set_writes_fail(false);

        // More than wait in the queue
        ERROR_LOG.clear();
        for n in 0..7 {
            log.log_simple_data(StoredDataValue::UInt(n)).await;
        }
        assert_eq!(logged(), []);
        log.log_simple_data(StoredDataValue::UInt(7)).await;
        log.log_data(
            noon(),
            smartcoaster_core::storage::historical::SimpleLogEntry::default(),
        )
        .await;
        assert_eq!(logged(), [(ErrorKind::DrinkLogNotWritten, 2, Some(0))]);
        process_log_queues(&storage).await;

        ERROR_LOG.clear();
        log.get_log_data_after_timestamp(noon(), channel).await;
        flash.lose_power_after(0);
        let read_all = async {
            loop {
                replies.next_message_pure().await;
            }
        };
        select(process_log_queues(&storage), read_all).await;
        assert_eq!(logged(), [(ErrorKind::DrinkLogNotRead, 1, Some(0))]);

        ERROR_LOG.clear();
        for _ in 0..3 {
            log.get_log_data_after_timestamp(noon(), channel).await;
        }
        assert_eq!(logged(), []);
        log.get_log_data_after_timestamp(noon(), channel).await;
        assert_eq!(logged(), [(ErrorKind::DrinkLogNotRead, 1, Some(0))]);
    });
}
