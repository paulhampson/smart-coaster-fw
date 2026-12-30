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

//! UT-SET, in part: the display timeout when none is stored. SET-07.
//!
//! One test only, because the time is shared through a `static`.

mod common;

use common::display::{Panel, display_manager};
use common::{MemorySettings, run_in_steps, wait_ms};
use embassy_futures::select::select;
use embassy_time::Duration;
use smartcoaster_core::hmi::screens::settings_menu::display_options::DisplayTimeoutOptions;
use smartcoaster_test_macros::req;

#[test]
#[should_panic(expected = "issue #13:")]
#[req("SET-07")]
fn default_timeout_is_the_one_in_the_menu() {
    let panel = Panel::default();
    let settings = &MemorySettings::default();

    run_in_steps(Duration::from_millis(100), async {
        let mut manager = display_manager(&panel, &settings).await;
        select(manager.run(), async {
            let timeout_ms = u64::from(DisplayTimeoutOptions::DEFAULT) * 60_000;
            wait_ms(1000).await;
            assert!(!panel.is_blank());
            wait_ms(timeout_ms - 2000).await;
            assert!(!panel.is_blank(), "issue #13: the display is off too early");
            wait_ms(3000).await;
            assert!(panel.is_blank());
        })
        .await;
    });
}
