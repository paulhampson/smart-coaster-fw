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

//! UT-SET: menu options convert to the values used, and back. TGT-01, TGT-02, SET-06, SET-07, SET-08.

use smartcoaster_core::hmi::screens::settings_menu::display_options::{
    DisplayBrightnessOptions, DisplayTimeoutOptions,
};
use smartcoaster_core::hmi::screens::settings_menu::led_brightness_options::LedBrightnessOptions;
use smartcoaster_core::hmi::screens::settings_menu::monitoring_options::MonitoringTargetPeriodOptions;
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_test_macros::req;

#[test]
#[req("SET-07")]
fn display_timeout_options() {
    let expected = [
        ("5 min", 5),
        ("10 min", 10),
        ("15 min", 15),
        ("30 min", 30),
        ("60 min", 60),
    ];
    assert_eq!(
        DisplayTimeoutOptions::option_strings(),
        expected.map(|e| e.0)
    );
    for (index, (_, minutes)) in expected.into_iter().enumerate() {
        assert_eq!(
            DisplayTimeoutOptions::option_index_to_minutes(index),
            minutes
        );
        assert_eq!(
            DisplayTimeoutOptions::minutes_to_option_index(minutes),
            index
        );
    }
}

#[test]
#[req("SET-06")]
fn display_brightness_options() {
    let expected = [("Low", 0), ("Medium", 128), ("High", 255)];
    assert_eq!(
        DisplayBrightnessOptions::option_strings(),
        expected.map(|e| e.0)
    );
    for (index, (_, value)) in expected.into_iter().enumerate() {
        assert_eq!(
            DisplayBrightnessOptions::option_index_to_brightness(index),
            value
        );
        assert_eq!(
            DisplayBrightnessOptions::from(value).to_option_index(),
            index
        );
    }
}

#[test]
#[req("SET-08")]
fn led_brightness_options() {
    let expected = [
        ("Off", 0),
        ("Low", 75),
        ("Medium", 128),
        ("High", 200),
        ("Max", 255),
    ];
    assert_eq!(
        LedBrightnessOptions::option_strings(),
        expected.map(|e| e.0)
    );
    for (index, (_, value)) in expected.into_iter().enumerate() {
        assert_eq!(
            LedBrightnessOptions::option_index_to_brightness(index),
            value
        );
        assert_eq!(LedBrightnessOptions::from(value).to_option_index(), index);
    }
}

#[test]
#[req("TGT-01")]
fn target_types_convert_to_stored_value_and_back() {
    use MonitoringTargetPeriodOptions::{Daily, Hourly};
    assert_eq!(
        MonitoringTargetPeriodOptions::option_strings(),
        ["Daily", "Hourly"]
    );
    for (option, stored) in [(Daily, 0u8), (Hourly, 1u8)] {
        assert_eq!(u8::from(option), stored);
        assert_eq!(MonitoringTargetPeriodOptions::try_from(stored), Ok(option));
        assert_eq!(
            MonitoringTargetPeriodOptions::try_from(stored as usize),
            Ok(option)
        );
    }
}

#[test]
#[req("TGT-01")]
fn a_target_type_that_is_missing_or_not_known_is_daily() {
    use MonitoringTargetPeriodOptions::{Daily, Hourly};
    let hourly = Some(SettingValue::SmallUInt(1));
    assert_eq!(MonitoringTargetPeriodOptions::from_setting(hourly), Hourly);
    for setting in [
        None,
        Some(SettingValue::SmallUInt(2)),
        Some(SettingValue::SmallUInt(255)),
        Some(SettingValue::UInt(1)),
    ] {
        let option = MonitoringTargetPeriodOptions::from_setting(setting);
        assert_eq!(option, Daily, "{setting:?}");
    }
}

#[test]
#[req("TGT-02")]
fn target_limits() {
    let limits = |id: SettingsAccessorId| {
        id.get_numeric_properties()
            .map(|p| (p.minimum_value, p.maximum_value))
    };
    assert_eq!(
        limits(SettingsAccessorId::MonitoringTargetDaily),
        Some((0, 10_000))
    );
    assert_eq!(
        limits(SettingsAccessorId::MonitoringTargetHourly),
        Some((0, 1_000))
    );
    assert_eq!(limits(SettingsAccessorId::SystemLedBrightness), None);
}

// Values that no option writes, such as from another firmware version

#[test]
#[req("SET-06")]
fn other_display_brightness_values_have_an_option() {
    for (value, option) in [(90, 0), (91, 1), (150, 1), (151, 2), (254, 2)] {
        let index = DisplayBrightnessOptions::from(value).to_option_index();
        assert_eq!(index, option, "{value}");
    }
}

#[test]
#[req("SET-08")]
fn other_led_brightness_values_have_an_option() {
    for (value, option) in [
        (40, 0),
        (41, 1),
        (90, 1),
        (91, 2),
        (150, 2),
        (151, 3),
        (254, 3),
    ] {
        let index = LedBrightnessOptions::from(value).to_option_index();
        assert_eq!(index, option, "{value}");
    }
}

#[test]
#[req("SET-07")]
fn other_timeouts_are_shown_as_the_default() {
    const DEFAULT: usize = 3; // 30 minutes
    assert_eq!(
        DisplayTimeoutOptions::option_index_to_minutes(DEFAULT),
        DisplayTimeoutOptions::DEFAULT
    );

    let shown = [0, 1, 6, 7, 59, 61, 255].map(DisplayTimeoutOptions::minutes_to_option_index);
    assert_eq!(shown, [DEFAULT; 7]);
}

#[test]
#[req("SET-07")]
fn an_index_that_is_not_a_timeout_option_gives_the_default() {
    for index in [5, 6, usize::MAX] {
        let minutes = DisplayTimeoutOptions::option_index_to_minutes(index);
        assert_eq!(minutes, DisplayTimeoutOptions::DEFAULT, "{index}");
    }
}
