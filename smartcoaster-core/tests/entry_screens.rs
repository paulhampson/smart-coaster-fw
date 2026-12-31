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

//! UI-SET, in part: values entered on the number and time screens reach the settings. TGT-02, TGT-03.

mod common;

use chrono::NaiveTime;
use common::{MemorySettings, run};
use embassy_sync::pubsub::PubSubChannel;
use smartcoaster_core::application::application_state::ApplicationState;
use smartcoaster_core::hmi::messaging::{UiActionChannel, UiRequestMessage};
use smartcoaster_core::hmi::screens::settings_screens::set_number::SetNumberScreen;
use smartcoaster_core::hmi::screens::settings_screens::set_time::SetTimeScreen;
use smartcoaster_core::hmi::screens::{UiInput, UiInputHandler};
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_test_macros::req;

/// Works the controls and returns the requests that the screen sends. In `inputs`, `+` turns the encoder clockwise, `-`
/// turns it back, and `.` presses the button.
fn enter(screen: &mut impl UiInputHandler, inputs: &str) -> Vec<UiRequestMessage> {
    let channel: &'static UiActionChannel = Box::leak(Box::new(PubSubChannel::new()));
    let publisher = channel.publisher().unwrap();
    let mut requests = channel.subscriber().unwrap();
    for input in inputs.chars() {
        let input = match input {
            '+' => UiInput::EncoderClockwise,
            '-' => UiInput::EncoderCounterClockwise,
            '.' => UiInput::ButtonPress,
            _ => panic!("unknown input {input}"),
        };
        run(screen.ui_input_handler(input, &publisher));
    }
    core::iter::from_fn(|| requests.try_next_message_pure()).collect()
}

const BACK_TO_SETTINGS: [UiRequestMessage; 1] =
    [UiRequestMessage::ChangeState(ApplicationState::Settings)];

#[test]
#[req("TGT-02")]
fn number_is_saved_to_its_setting() {
    for id in [
        SettingsAccessorId::MonitoringTargetDaily,
        SettingsAccessorId::MonitoringTargetHourly,
    ] {
        let settings = &MemorySettings::default();
        let mut screen = SetNumberScreen::new("Label", "ml", 200, 0, 1000, id, &settings);
        // Hundreds up by 2, tens down by 1, then past the units to Save
        assert_eq!(enter(&mut screen, "+.++.+.-.++"), []);
        assert_eq!(settings.value(id), None, "not saved yet");
        assert_eq!(enter(&mut screen, "."), BACK_TO_SETTINGS);
        assert_eq!(settings.value(id), Some(SettingValue::UInt(390)));
    }
}

#[test]
#[req("TGT-02")]
fn number_stays_within_its_limit() {
    let id = SettingsAccessorId::MonitoringTargetHourly;
    let settings = &MemorySettings::default();
    let mut screen = SetNumberScreen::new("Label", "ml", 200, 0, 1000, id, &settings);
    assert_eq!(enter(&mut screen, ".++.++++."), BACK_TO_SETTINGS);
    assert_eq!(settings.value(id), Some(SettingValue::UInt(1000)));
}

#[test]
#[req("SET-15")]
fn the_empty_limit_stays_from_10_to_999_g() {
    let id = SettingsAccessorId::EmptyCoasterLimitGrams;
    let limits = id.get_numeric_properties().unwrap();
    let (min, max) = (limits.minimum_value, limits.maximum_value);
    // Hundreds down by 1, or up by 10. Then past the tens and units to Save
    for (inputs, expected) in [(".-.+++.", 10), (".++++++++++.+++.", 999)] {
        let settings = &MemorySettings::default();
        let mut screen = SetNumberScreen::new("Label", "g", 30, min, max, id, &settings);
        assert_eq!(enter(&mut screen, inputs), BACK_TO_SETTINGS);
        assert_eq!(settings.value(id), Some(SettingValue::UInt(expected)));
    }
}

#[test]
#[req("TGT-03")]
fn time_is_saved_to_its_setting() {
    let id = SettingsAccessorId::MonitoringDailyTargetTime;
    let settings = &MemorySettings::default();
    let start = NaiveTime::from_hms_opt(18, 30, 0).unwrap();
    let mut screen = SetTimeScreen::new("Label", start, id, &settings);
    assert_eq!(enter(&mut screen, ".++.+.-.+."), BACK_TO_SETTINGS);
    let expected = NaiveTime::from_hms_opt(20, 29, 0).unwrap();
    assert_eq!(settings.value(id), Some(SettingValue::Time(expected)));
}

#[test]
#[req("TGT-02", "TGT-03")]
fn cancel_saves_nothing() {
    let settings = &MemorySettings::default();
    let id = SettingsAccessorId::MonitoringTargetDaily;
    let mut screen = SetNumberScreen::new("Label", "ml", 200, 0, 1000, id, &settings);
    // Change the first digit, then go back one place, to Cancel
    assert_eq!(enter(&mut screen, ".+.-."), BACK_TO_SETTINGS);
    assert_eq!(settings.value(id), None);

    let id = SettingsAccessorId::MonitoringDailyTargetTime;
    let mut screen = SetTimeScreen::new("Label", NaiveTime::default(), id, &settings);
    assert_eq!(enter(&mut screen, ".+.-."), BACK_TO_SETTINGS);
    assert_eq!(settings.value(id), None);
}
