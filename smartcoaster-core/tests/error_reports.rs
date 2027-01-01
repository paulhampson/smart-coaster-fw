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

//! CT-WGH, CT-RTC, CT-APP and CT-STO, in part: what goes wrong in each task is reported to the error log. NVM-08.
//!
//! The error log is a `static`, so each test begins with `clean_start`, inside `run_slowly`.

mod common;

use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use common::{MemorySettings, RamFlash, SETTINGS_RANGE, SharedStorage, Storage};
use common::{leak, run_slowly, wait_ms};
use ds323x::DateTimeAccess;
use embassy_futures::select::{Either, select};
use embassy_sync::pubsub::PubSubChannel;
use sh1106::displayrotation::DisplayRotation;
use sh1106::displaysize::DisplaySize;
use sh1106::interface::DisplayInterface;
use sh1106::mode::GraphicsMode;
use sh1106::mode::displaymode::DisplayModeTrait;
use sh1106::properties::DisplayProperties;
use smartcoaster_core::application::messaging::ApplicationChannel;
use smartcoaster_core::application::weighing_manager::WeighingManager;
use smartcoaster_core::hmi::display::DisplayManager;
use smartcoaster_core::hmi::messaging::UiActionChannel;
use smartcoaster_core::rtc::accessor::set_date_time;
use smartcoaster_core::rtc::control::RtcControl;
use smartcoaster_core::rtc::signal::RTC_TIME_UPDATE;
use smartcoaster_core::storage::StoredDataValue;
use smartcoaster_core::storage::error_log::{ERROR_LOG, ErrorEnd, ErrorKind};
use smartcoaster_core::storage::historical::accessor::HistoricalLogAccessor;
use smartcoaster_core::storage::historical::manager::process_log_queues;
use smartcoaster_core::storage::historical::messaging::HistoricalLogChannel;
use smartcoaster_core::storage::settings::accessor::{
    FlashSettingsAccessor, initialise_settings, process_save_queue,
};
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessor, SettingsAccessorId};
use smartcoaster_core::storage::storage_manager::StoredLogConfig;
use smartcoaster_core::weight::WeighingSystem;
use smartcoaster_core::weight::messaging::{WeightChannel, WeightRequestChannel};
use smartcoaster_test_macros::req;
use std::cell::Cell;

fn noon() -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    date.and_hms_opt(12, 0, 0).unwrap()
}

fn clean_start() {
    ERROR_LOG.clear();
    ERROR_LOG.read_clock(noon());
}

/// Each error in the log, how often it happened, and for how long in seconds, unless it still lasts
fn logged() -> Vec<(ErrorKind, u16, Option<i64>)> {
    ERROR_LOG.with(|log| {
        let errors = log.newest_first().map(|error| {
            let length = match error.end {
                ErrorEnd::Now => None,
                ErrorEnd::At(end) => Some((end - error.first.unwrap()).num_seconds()),
                ErrorEnd::NotKnown => panic!("the end is not known"),
            };
            (error.kind.unwrap(), error.count, length)
        });
        errors.collect()
    })
}

async fn run_with(task: impl Future, script: impl Future) {
    if let Either::First(_) = select(task, script).await {
        panic!("the task stopped");
    }
}

struct Scale<'a>(&'a Cell<bool>);

impl WeighingSystem for Scale<'_> {
    type Error = ();

    async fn stabilize_measurements(&mut self) -> Result<(), ()> {
        unimplemented!()
    }

    async fn tare(&mut self) -> Result<(), ()> {
        unimplemented!()
    }

    async fn calibrate(&mut self, _: f32) -> Result<(), ()> {
        unimplemented!()
    }

    async fn get_instantaneous_weight_grams(&mut self) -> Result<f32, ()> {
        if self.0.get() { Err(()) } else { Ok(1.0) }
    }

    async fn get_reading(&mut self) -> Result<f32, ()> {
        unimplemented!()
    }
}

#[test]
#[req("NVM-08")]
fn a_scale_that_does_not_answer() {
    run_slowly(async {
        clean_start();
        let requests: &WeightRequestChannel = leak(PubSubChannel::new());
        let weights: &WeightChannel = leak(PubSubChannel::new());
        let is_broken = Cell::new(false);
        let mut task = WeighingManager::new(
            requests.subscriber().unwrap(),
            weights.publisher().unwrap(),
            Scale(&is_broken),
        );
        run_with(task.run(), async {
            wait_ms(1100).await;
            assert_eq!(logged(), []);
            is_broken.set(true);
            wait_ms(10_000).await;
            assert_eq!(logged(), [(ErrorKind::ScaleNotAnswering, 1, None)]);
            is_broken.set(false);
            wait_ms(1000).await;
            assert_eq!(logged(), [(ErrorKind::ScaleNotAnswering, 1, Some(10))]);
        })
        .await;
    });
}

/// Gives the same time again and again
struct Chip<'a> {
    fails: &'a Cell<bool>,
    cannot_be_set: &'a Cell<bool>,
}

impl DateTimeAccess for Chip<'_> {
    type Error = &'static str;

    fn datetime(&mut self) -> Result<NaiveDateTime, Self::Error> {
        if self.fails.get() {
            return Err("no answer");
        }
        Ok(noon())
    }

    fn set_datetime(&mut self, _: &NaiveDateTime) -> Result<(), Self::Error> {
        if self.cannot_be_set.get() {
            return Err("no answer");
        }
        Ok(())
    }
}

#[test]
#[req("NVM-08")]
fn a_clock_that_does_not_answer_or_cannot_be_set() {
    run_slowly(async {
        RTC_TIME_UPDATE.sender().clear();
        clean_start();
        let (fails, cannot_be_set) = (Cell::new(true), Cell::new(false));
        // At the start already
        let mut task = RtcControl::new(Chip {
            fails: &fails,
            cannot_be_set: &cannot_be_set,
        });
        assert_eq!(logged(), [(ErrorKind::ClockNotAnswering, 1, None)]);
        run_with(task.run(), async {
            wait_ms(3500).await;
            assert_eq!(logged(), [(ErrorKind::ClockNotAnswering, 1, None)]);
            fails.set(false);
            wait_ms(1000).await;
            let [(ErrorKind::ClockNotAnswering, 1, Some(_))] = logged()[..] else {
                panic!("{:?}", logged())
            };

            ERROR_LOG.clear();
            set_date_time(noon());
            wait_ms(1000).await;
            assert_eq!(logged(), []);
            cannot_be_set.set(true);
            set_date_time(noon());
            wait_ms(1000).await;
            assert_eq!(logged(), [(ErrorKind::ClockNotSet, 1, Some(0))]);
        })
        .await;
    });
}

#[test]
#[req("NVM-08")]
fn errors_have_the_time_of_the_clock() {
    run_slowly(async {
        ERROR_LOG.clear();
        ERROR_LOG.read_clock(noon() - TimeDelta::days(500));
        let (fails, cannot_be_set) = (Cell::new(false), Cell::new(false));
        let mut task = RtcControl::new(Chip {
            fails: &fails,
            cannot_be_set: &cannot_be_set,
        });
        let first = || {
            ERROR_LOG.happen(ErrorKind::SettingNotSaved);
            let first = ERROR_LOG.with(|log| log.newest_first().next().unwrap().first);
            ERROR_LOG.clear();
            first
        };
        assert_eq!(first(), Some(noon()), "after the first reading");
        ERROR_LOG.read_clock(noon() - TimeDelta::days(500));
        run_with(task.run(), async {
            wait_ms(1100).await;
            assert_eq!(first(), Some(noon()), "after a later one");
        })
        .await;
    });
}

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
