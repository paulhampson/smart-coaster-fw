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

//! CT-DSP, in part: the display says when it turns off and on, and a message turns it on. DSP-10.
//!
//! One test only, because the time is shared through a `static`.

mod common;

use common::display::{APPLICATION, Panel, REQUESTS, display_manager};
use common::{MemorySettings, run_in_steps, wait_ms};
use embassy_futures::select::select;
use embassy_time::Duration;
use smartcoaster_core::application::application_state::{
    ApplicationState, CalibrationStateSubstates,
};
use smartcoaster_core::application::messaging::{ApplicationData, ApplicationMessage};
use smartcoaster_core::hmi::messaging::UiRequestMessage::DisplayIsOn;
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_test_macros::req;

#[test]
#[req("DSP-10")]
fn the_display_says_when_it_is_off_and_is_woken_by_a_message() {
    let panel = Panel::default();
    let settings = &MemorySettings::with(&[(
        SettingsAccessorId::DisplayTimeoutMinutes,
        SettingValue::SmallUInt(5),
    )]);

    run_in_steps(Duration::from_millis(100), async {
        let mut manager = display_manager(&panel, &settings).await;
        let mut requests = REQUESTS.subscriber().unwrap();
        let application = APPLICATION.publisher().unwrap();
        select(manager.run(), async {
            let error = ApplicationState::ErrorScreenWithMessage("An error");
            let step = ApplicationData::CalibrationSubstate(CalibrationStateSubstates::Wait);
            for state in [ApplicationState::Calibration, error] {
                let state = ApplicationMessage::ApplicationStateUpdate(state);
                application.publish(state).await;
                wait_ms(1000).await;
                let picture = panel.frame();
                let wake = ApplicationMessage::WakeDisplay;
                wait_ms(4 * 60_000).await;
                application.publish(wake.clone()).await;
                wait_ms(4 * 60_000).await;
                assert!(!panel.is_blank(), "it did not start the time again");
                assert!(requests.try_next_message_pure().is_none());

                wait_ms(61_000).await;
                assert!(panel.is_blank(), "still on");
                assert_eq!(requests.try_next_message_pure(), Some(DisplayIsOn(false)));
                application.publish(wake).await;
                wait_ms(200).await;
                assert!(panel.frame() == picture, "the picture is not back");
                assert_eq!(requests.try_next_message_pure(), Some(DisplayIsOn(true)));
            }

            // A step of calibration counts as a change of screen
            wait_ms(5 * 60_000).await;
            assert!(panel.is_blank());
            let calibration = ApplicationState::Calibration;
            for message in [
                ApplicationMessage::ApplicationStateUpdate(calibration),
                ApplicationMessage::ApplicationDataUpdate(step),
            ] {
                application.publish(message).await;
                wait_ms(4 * 60_000).await;
                assert!(!panel.is_blank());
            }
        })
        .await;
    });
}
