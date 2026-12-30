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

//! CT-MON, in part: the drink monitor with an hourly target. TGT-06, MON-06, MON-07.
//!
//! One test only, because the log, the settings channel and the time are shared through `static`s.

mod common;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use common::drink_monitor::{NOTICED_MS, STORAGE, Scale, Sent, assert_last, run_monitor};
use common::{MemorySettings, RamFlash, SETTINGS_RANGE, run_slowly, wait_ms};
use smartcoaster_core::drink_monitor::messaging::DrinkMonitoringUpdate as Update;
use smartcoaster_core::rtc::signal::RTC_TIME_UPDATE;
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_test_macros::req;
use std::cell::Cell;

fn time(day: u32, hour: u32, minute: u32) -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
    date.and_hms_opt(hour, minute, 0).unwrap()
}

#[test]
#[req("TGT-06", "MON-06", "MON-07")]
fn hourly_target_does_not_depend_on_the_day() {
    let settings = MemorySettings::with(&[
        (
            SettingsAccessorId::MonitoringTargetType,
            SettingValue::SmallUInt(1), // hourly
        ),
        (
            SettingsAccessorId::MonitoringTargetHourly,
            SettingValue::UInt(125),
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
    let scale = Scale(Cell::new(Ok(500.0)));
    let sent = Sent::default();

    run_slowly(async {
        let flash = RamFlash::new();
        STORAGE.lock().await.initialise(flash, SETTINGS_RANGE).await;
        RTC_TIME_UPDATE.sender().send(time(30, 10, 0));

        let script = async {
            wait_ms(5000).await;
            let updates = sent.take();
            assert_last(&updates, Update::TargetRate(125.0));
            assert_last(&updates, Update::LastHour(false));

            scale.0.set(Ok(0.0));
            wait_ms(NOTICED_MS).await;
            scale.0.set(Ok(300.0));
            wait_ms(NOTICED_MS).await;
            let updates = sent.take();
            assert_last(&updates, Update::TotalConsumed(200.0));
            assert_last(&updates, Update::LastHourConsumptionRate(200.0));
            assert_last(&updates, Update::DayAverageHourlyConsumptionRate(20.0));
            assert_last(&updates, Update::TargetRate(125.0));

            // Hours later the drink is outside the last hour. In daily mode, 20:30 is after the target time
            RTC_TIME_UPDATE.sender().send(time(30, 20, 30));
            wait_ms(61_000).await;
            let updates = sent.take();
            assert_last(&updates, Update::LastHourConsumptionRate(0.0));
            assert_last(
                &updates,
                Update::DayAverageHourlyConsumptionRate(200.0 / 20.5),
            );
            assert_last(&updates, Update::TargetRate(125.0));
            let daily_only = |update: &&Update| {
                matches!(update, Update::LastHour(_) | Update::TargetConsumption(_))
            };
            assert_eq!(updates.iter().find(daily_only), None);
        };
        run_monitor(&scale, &settings, &sent, script).await;
    });
}
