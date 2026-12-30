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

//! UI-SET, in part: the date and time screen sets the clock, or a setting. TIM-02.
//!
//! One test only, because the time to set is shared through a `static`.

mod common;

use chrono::{NaiveDate, NaiveDateTime};
use common::{MemorySettings, run};
use embassy_sync::pubsub::PubSubChannel;
use smartcoaster_core::hmi::messaging::UiActionChannel;
use smartcoaster_core::hmi::screens::settings_screens::set_date_time::SetDateTimeScreen;
use smartcoaster_core::hmi::screens::{UiInput, UiInputHandler};
use smartcoaster_core::rtc::signal::RTC_SET_TIME;
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_test_macros::req;

static REQUESTS: UiActionChannel = PubSubChannel::new();

fn date_time(day: u32, hour: u32) -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
    date.and_hms_opt(hour, 15, 0).unwrap()
}

#[test]
#[req("TIM-02")]
fn date_and_time_reach_the_clock_or_a_setting() {
    let publisher = REQUESTS.publisher().unwrap();
    let settings = &MemorySettings::default();
    let some_id = SettingsAccessorId::MonitoringDisplayIndex;

    let enter = |setting, inputs: &str| {
        let mut screen = SetDateTimeScreen::new("Label", date_time(29, 9), setting, &settings);
        for input in inputs.chars() {
            let input = match input {
                '+' => UiInput::EncoderClockwise,
                '-' => UiInput::EncoderCounterClockwise,
                _ => UiInput::ButtonPress,
            };
            run(screen.ui_input_handler(input, &publisher));
        }
    };

    // Day up by 1. Then month, year, and hour up by 2. Then minute, Save
    enter(None, ".+.+++.++.++.");
    assert_eq!(RTC_SET_TIME.try_take(), Some(date_time(30, 11)));

    enter(Some(some_id), ".+.+++.++.++.");
    assert_eq!(RTC_SET_TIME.try_take(), None);
    let expected = SettingValue::DateTime(date_time(30, 11));
    assert_eq!(settings.value(some_id), Some(expected));

    // Day up by 1, then back one place, to Cancel
    enter(None, ".+.-.");
    assert_eq!(RTC_SET_TIME.try_take(), None);
}
