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

//! UT-SET, in part: a display timeout chosen in the menu is the one used. SET-07.
//!
//! One test only, because the time is shared through a `static`.

mod common;

use common::display::{APPLICATION, Panel, display_manager};
use common::{MemorySettings, run_in_steps, wait_ms};
use embassy_futures::select::select;
use embassy_time::Duration;
use smartcoaster_core::application::messaging::{ApplicationData, ApplicationMessage};
use smartcoaster_core::hmi::messaging::HmiMessage;
use smartcoaster_core::hmi::rotary_encoder::Direction;
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_test_macros::req;

#[test]
#[req("SET-07")]
fn chosen_timeout_is_used_at_once() {
    let panel = Panel::default();
    let settings = &MemorySettings::default();

    run_in_steps(Duration::from_millis(100), async {
        let mut manager = display_manager(&panel, &settings).await;
        let application = APPLICATION.publisher().unwrap();
        select(manager.run(), async {
            wait_ms(1000).await;
            for minutes in [5, 10, 15, 30, 60] {
                let timeout = ApplicationData::DisplayTimeout(minutes);
                application
                    .publish(ApplicationMessage::ApplicationDataUpdate(timeout))
                    .await;
                let turn = HmiMessage::EncoderUpdate(Direction::Clockwise);
                application
                    .publish(ApplicationMessage::HmiInput(turn))
                    .await;

                wait_ms(u64::from(minutes) * 60_000 - 1000).await;
                assert!(!panel.is_blank(), "off before {minutes} minutes");
                wait_ms(2000).await;
                assert!(panel.is_blank(), "still on after {minutes} minutes");
                assert_eq!(
                    settings.value(SettingsAccessorId::DisplayTimeoutMinutes),
                    Some(SettingValue::SmallUInt(minutes))
                );
            }
        })
        .await;
    });
}
