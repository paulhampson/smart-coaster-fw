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

//! The display manager on a fake display: stored brightness and timeout are used. SET-06, SET-07.
//!
//! One test only, because the time is shared through a `static`.

mod common;

use common::display::{APPLICATION, Panel, display_manager};
use common::{MemorySettings, run_slowly, wait_ms};
use embassy_futures::select::select;
use smartcoaster_core::application::application_state::ApplicationState;
use smartcoaster_core::application::messaging::{ApplicationData, ApplicationMessage};
use smartcoaster_core::hmi::messaging::HmiMessage;
use smartcoaster_core::hmi::rotary_encoder::Direction;
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_test_macros::req;

#[test]
#[req("SET-06", "SET-07")]
fn stored_brightness_and_timeout_are_used() {
    let panel = Panel::default();
    let settings = &MemorySettings::with(&[
        (
            SettingsAccessorId::SystemDisplayBrightness,
            SettingValue::SmallUInt(77),
        ),
        (
            SettingsAccessorId::DisplayTimeoutMinutes,
            SettingValue::SmallUInt(5),
        ),
    ]);

    run_slowly(async {
        let mut manager = display_manager(&panel, &settings).await;
        assert_eq!(panel.contrast.get(), 77);
        assert!(panel.is_blank());

        let application = APPLICATION.publisher().unwrap();
        select(manager.run(), async {
            wait_ms(1000).await;
            assert!(!panel.is_blank());
            let start_up = panel.frame();

            let about = ApplicationMessage::ApplicationStateUpdate(ApplicationState::AboutScreen);
            application.publish(about).await;
            wait_ms(1000).await;
            assert!(!panel.is_blank());
            assert!(panel.frame() != start_up, "the screen did not change");

            // Goes blank 5 minutes after the last activity
            wait_ms(4 * 60_000 + 58_000).await;
            assert!(!panel.is_blank());
            wait_ms(2_000).await;
            assert!(panel.is_blank());

            let turn = HmiMessage::EncoderUpdate(Direction::Clockwise);
            application
                .publish(ApplicationMessage::HmiInput(turn))
                .await;
            wait_ms(1000).await;
            assert!(!panel.is_blank());

            let brighter = ApplicationData::DisplayBrightness(255);
            application
                .publish(ApplicationMessage::ApplicationDataUpdate(brighter))
                .await;
            wait_ms(1000).await;
            assert_eq!(panel.contrast.get(), 255);
            assert_eq!(
                settings.value(SettingsAccessorId::SystemDisplayBrightness),
                Some(SettingValue::SmallUInt(255))
            );
        })
        .await;
    });
}
