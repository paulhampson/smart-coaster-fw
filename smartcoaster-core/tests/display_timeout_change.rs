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
use common::{MemorySettings, catch_known_panic, run_in_steps, wait_ms};
use embassy_futures::select::{Either, select};
use embassy_time::Duration;
use smartcoaster_core::application::messaging::{ApplicationData, ApplicationMessage};
use smartcoaster_core::hmi::messaging::HmiMessage;
use smartcoaster_core::hmi::rotary_encoder::Direction;
use smartcoaster_test_macros::req;
use std::cell::Cell;

#[test]
#[should_panic(expected = "issue #9:")]
#[req("SET-07")]
fn chosen_timeout_is_used_at_once() {
    const MINUTES: u8 = 10;
    let panel = Panel::default();
    let settings = &MemorySettings::default();
    let chosen = Cell::new(false);

    let run = || {
        run_in_steps(Duration::from_millis(100), async {
            let mut manager = display_manager(&panel, &settings).await;
            let application = APPLICATION.publisher().unwrap();
            let script = async {
                wait_ms(1000).await;
                assert!(!panel.is_blank());
                chosen.set(true);
                let timeout = ApplicationData::DisplayTimeout(MINUTES);
                application
                    .publish(ApplicationMessage::ApplicationDataUpdate(timeout))
                    .await;
                let turn = HmiMessage::EncoderUpdate(Direction::Clockwise);
                application
                    .publish(ApplicationMessage::HmiInput(turn))
                    .await;

                wait_ms(u64::from(MINUTES) * 60_000 - 1000).await;
                let on_before = !panel.is_blank();
                wait_ms(2000).await;
                (on_before, panel.is_blank())
            };
            match select(manager.run(), script).await {
                Either::Second(result) => result,
                Either::First(_) => unreachable!(),
            }
        })
    };
    // The bug is a multiplication that overflows. That is a panic here, and a wrong timeout in the released firmware
    let result = catch_known_panic("attempt to multiply with overflow", run);
    assert!(chosen.get(), "stopped before the timeout was chosen");
    let result = result.expect("issue #9: the chosen timeout caused an overflow");
    assert_eq!(
        result,
        (true, true),
        "on before and off after {MINUTES} minutes"
    );
}
