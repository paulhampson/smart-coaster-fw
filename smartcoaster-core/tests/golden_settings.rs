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

//! UI-SET: the entry, confirmation, calibration, diagnostic, About, start-up and error screens match their reference
//! images. WGH-02, TGT-02, SET-09, SET-10, SET-12, TIM-02, SYS-02, SYS-03.

mod common;

use chrono::NaiveTime;
use common::MemorySettings;
use common::golden::{Golden, pixels};
use common::screens::{BUILD_INFO, Screens, with_screens};
use smartcoaster_core::application::application_state::CalibrationStateSubstates::{
    Calibration, CalibrationDone, Tare, Wait,
};
use smartcoaster_core::application::application_state::{ApplicationState, ConfirmationId};
use smartcoaster_core::application::messaging::ApplicationData;
use smartcoaster_core::hmi::screens::settings_screens::about::BuildInfo;
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_test_macros::req;

fn settings(target_type: u8) -> MemorySettings {
    let target_time = NaiveTime::from_hms_opt(21, 0, 0).unwrap();
    MemorySettings::with(&[
        (
            SettingsAccessorId::MonitoringTargetType,
            SettingValue::SmallUInt(target_type),
        ),
        (
            SettingsAccessorId::MonitoringTargetDaily,
            SettingValue::UInt(2000),
        ),
        (
            SettingsAccessorId::MonitoringTargetHourly,
            SettingValue::UInt(250),
        ),
        (
            SettingsAccessorId::MonitoringDailyTargetTime,
            SettingValue::Time(target_time),
        ),
    ])
}

/// Highlights each field of an entry screen in turn, and edits those before Save and Cancel.
async fn add_fields(golden: &mut Golden, screens: &Screens, screen: &str, fields: &[&str]) {
    for field in fields {
        golden.add(format!("{screen}-{field}"), &screens.frame().await);
        screens.input(".").await;
        golden.add(format!("{screen}-{field}-editing"), &screens.frame().await);
        screens.input(".+").await;
    }
    golden.add(format!("{screen}-save"), &screens.frame().await);
    screens.input("+").await;
    golden.add(format!("{screen}-cancel"), &screens.frame().await);
}

async fn add_entry_screens(golden: &mut Golden, screens: &Screens) {
    let target = ApplicationState::NumberEntry(SettingsAccessorId::MonitoringTargetDaily);
    screens.state(target).await;
    let digits = ["digit-1", "digit-2", "digit-3", "digit-4", "digit-5"];
    add_fields(golden, screens, "daily-target", &digits).await;

    let empty_limit = ApplicationState::NumberEntry(SettingsAccessorId::EmptyCoasterLimitGrams);
    screens.state(empty_limit).await;
    let digits = ["digit-1", "digit-2", "digit-3"];
    add_fields(golden, screens, "empty-limit", &digits).await;

    let target_time = ApplicationState::TimeEntry(SettingsAccessorId::MonitoringDailyTargetTime);
    screens.state(target_time).await;
    add_fields(golden, screens, "target-time", &["hour", "minute"]).await;

    screens.state(ApplicationState::SetSystemDateTime).await;
    let fields = ["day", "month", "year", "hour", "minute"];
    add_fields(golden, screens, "date-time", &fields).await;
}

async fn add_message_screens(golden: &mut Golden, screens: &Screens) {
    let clear = ApplicationState::ConfirmationScreen(ConfirmationId::ClearHistoricalConsumptionLog);
    screens.state(clear).await;
    golden.add("clear-data-no", &screens.frame().await);
    screens.input("+").await;
    golden.add("clear-data-yes", &screens.frame().await);

    let update_mode = ApplicationState::ConfirmationScreen(ConfirmationId::StartUpdateMode);
    screens.state(update_mode).await;
    golden.add("update-mode-no", &screens.frame().await);
    screens.input("+").await;
    golden.add("update-mode-yes", &screens.frame().await);

    screens.state(ApplicationState::Calibration).await;
    for (name, step) in [
        ("calibration-empty", Tare),
        ("calibration-wait", Wait),
        ("calibration-add-mass", Calibration(500)),
        ("calibration-complete", CalibrationDone),
    ] {
        screens
            .data(ApplicationData::CalibrationSubstate(step))
            .await;
        golden.add(name, &screens.frame().await);
    }

    for (name, message) in [
        ("error-calibration", "Scale calibration failed"),
        ("error-reading", "Scale reading failed"),
    ] {
        screens
            .state(ApplicationState::ErrorScreenWithMessage(message))
            .await;
        golden.add(name, &screens.frame().await);
    }
}

async fn add_diagnostic_screens(golden: &mut Golden, screens: &Screens) {
    screens.state(ApplicationState::TestScreen).await;
    golden.add("test-mode-start", &screens.frame().await);
    screens.input("++-.").await;
    screens.data(ApplicationData::Weight(312.4)).await;
    golden.add("test-mode-used", &screens.frame().await);
    screens.data(ApplicationData::Weight(-5.0)).await;
    golden.add("test-mode-negative-weight", &screens.frame().await);

    screens.state(ApplicationState::HeapStatus).await;
    let (used, free) = (1532, 14852);
    screens
        .data(ApplicationData::HeapStatus { used, free })
        .await;
    golden.add("heap-status", &screens.frame().await);
}

/// The long lines move with each redraw, so this uses the first frame.
fn add_about(golden: &mut Golden, name: &str, build_info: BuildInfo) {
    with_screens(&MemorySettings::default(), build_info, async |screens| {
        screens.state(ApplicationState::AboutScreen).await;
        golden.add(name, &screens.latest_frame());
    });
}

#[test]
#[req(
    "WGH-02", "TGT-02", "SET-09", "SET-10", "SET-12", "TIM-02", "SYS-02", "SYS-03", "SET-15"
)]
fn settings_screens_match_their_references() {
    let mut golden = Golden::new("settings");
    let daily = 0;
    with_screens(&settings(daily), BUILD_INFO, async |screens| {
        golden.add("start-up", &screens.frame().await);
        add_entry_screens(&mut golden, &screens).await;
        add_message_screens(&mut golden, &screens).await;
        add_diagnostic_screens(&mut golden, &screens).await;
    });

    let hourly = 1;
    with_screens(&settings(hourly), BUILD_INFO, async |screens| {
        let target = ApplicationState::NumberEntry(SettingsAccessorId::MonitoringTargetDaily);
        screens.state(target).await;
        let digits = ["digit-1", "digit-2", "digit-3", "digit-4"];
        add_fields(&mut golden, &screens, "hourly-target", &digits).await;
    });

    add_about(&mut golden, "about", BUILD_INFO);
    let local_build = BuildInfo {
        package_version: "2026.1.999-dev",
        version: "1.2.999-dev",
        bootloader_version: Some("0.4.999-dev"),
        git_tags: Some(""),
        git_dirty: Some(true),
        ..BUILD_INFO
    };
    add_about(&mut golden, "about-local-build", local_build);
    let release_candidate = BuildInfo {
        package_version: "2026.2.0-rc1",
        version: "1.2.3-rc1",
        bootloader_version: None,
        git_tags: Some("v2026.2.0-rc1"),
        ..BUILD_INFO
    };
    add_about(&mut golden, "about-unknown-bootloader", release_candidate);
    with_screens(&MemorySettings::default(), BUILD_INFO, async |screens| {
        screens.state(ApplicationState::AboutScreen).await;
        screens.input("+").await;
        golden.add("about-moved-down", &screens.frame().await);
    });
    golden.check();
}

/// The first item of the Drink Monitoring menu, which is the target type, and the target screen.
fn target_screens(target_type: u8) -> Vec<Vec<u8>> {
    let mut frames = Vec::new();
    with_screens(&settings(target_type), BUILD_INFO, async |screens| {
        screens.state(ApplicationState::Settings).await;
        screens.input(".").await;
        frames.push(pixels(&screens.frame().await));
        let target = ApplicationState::NumberEntry(SettingsAccessorId::MonitoringTargetDaily);
        screens.state(target).await;
        frames.push(pixels(&screens.frame().await));
    });
    frames
}

#[test]
#[req("TGT-01")]
fn a_target_type_that_is_not_known_is_shown_as_daily() {
    let daily = target_screens(0);
    assert!(target_screens(1) != daily);
    for unknown in [2, 255] {
        assert!(target_screens(unknown) == daily, "{unknown}");
    }
}
