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

//! UT-SET, in part: the drink monitor when the stored target type is not a known one. TGT-01.
//!
//! One test only, because the log, the settings channel and the time are shared through `static`s.

mod common;

use chrono::{NaiveDate, NaiveDateTime};
use common::drink_monitor::{STORAGE, Scale, Sent, assert_last, run_monitor};
use common::{MemorySettings, RamFlash, SETTINGS_RANGE, run_slowly, wait_ms};
use smartcoaster_core::drink_monitor::messaging::DrinkMonitoringUpdate as Update;
use smartcoaster_core::hmi::screens::settings_menu::monitoring_options::MonitoringTargetPeriodOptions::{
    Daily, Hourly,
};
use smartcoaster_core::rtc::signal::RTC_TIME_UPDATE;
use smartcoaster_core::storage::settings::messaging::{
    SETTINGS_CHANNEL, SettingData, SettingsMessage,
};
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_test_macros::req;
use std::cell::Cell;

fn time(day: u32, hour: u32, minute: u32) -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
    date.and_hms_opt(hour, minute, 0).unwrap()
}

#[test]
#[req("TGT-01")]
fn unknown_target_type_is_daily() {
    let settings = MemorySettings::with(&[
        (
            SettingsAccessorId::MonitoringTargetType,
            SettingValue::SmallUInt(2),
        ),
        (
            SettingsAccessorId::MonitoringTargetDaily,
            SettingValue::UInt(2000),
        ),
    ]);
    let scale = Scale(Cell::new(Ok(0.0)));
    let sent = Sent::default();

    run_slowly(async {
        let flash = RamFlash::new();
        STORAGE.lock().await.initialise(flash, SETTINGS_RANGE).await;
        RTC_TIME_UPDATE.sender().send(time(30, 10, 0));

        let change_type = |id| {
            let data = SettingData {
                setting_id: SettingsAccessorId::MonitoringTargetType,
                value: SettingValue::SmallUInt(id),
            };
            SETTINGS_CHANNEL
                .immediate_publisher()
                .publish_immediate(SettingsMessage::Change(data));
        };
        let script = async {
            wait_ms(5000).await;
            let updates = sent.take();
            assert_last(&updates, Update::TargetMode(Daily));
            assert_last(&updates, Update::TargetConsumption(2000.0));

            // The same when the setting changes
            change_type(1);
            wait_ms(1000).await;
            assert_last(&sent.take(), Update::TargetMode(Hourly));
            change_type(2);
            wait_ms(1000).await;
            let updates = sent.take();
            assert_last(&updates, Update::TargetMode(Daily));
            assert_last(&updates, Update::TargetConsumption(2000.0));
        };
        run_monitor(&scale, &settings, &sent, script).await;
    });
}
