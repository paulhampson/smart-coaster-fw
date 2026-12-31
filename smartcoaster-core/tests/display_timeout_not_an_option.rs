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

//! UT-SET, in part: a stored display timeout that is not an option counts as the default. SET-07.
//!
//! One test only, because the time is shared through a `static`.

mod common;

use common::display::{Panel, display_manager};
use common::{MemorySettings, run_in_steps, wait_ms};
use embassy_futures::select::select;
use embassy_time::Duration;
use smartcoaster_core::hmi::screens::settings_menu::display_options::DisplayTimeoutOptions;
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_test_macros::req;

#[test]
#[req("SET-07", "DSP-10")]
fn other_stored_timeouts_are_used_as_the_default() {
    let timeout_ms = u64::from(DisplayTimeoutOptions::DEFAULT) * 60_000;
    for minutes in [0, 7, 255] {
        let panel = Panel::default();
        let stored = SettingValue::SmallUInt(minutes);
        let settings =
            &MemorySettings::with(&[(SettingsAccessorId::DisplayTimeoutMinutes, stored)]);

        run_in_steps(Duration::from_millis(100), async {
            let mut manager = display_manager(&panel, &settings).await;
            select(manager.run(), async {
                wait_ms(timeout_ms - 1000).await;
                assert!(!panel.is_blank(), "off too early with {minutes} stored");
                wait_ms(2000).await;
                assert!(panel.is_blank(), "still on with {minutes} stored");
            })
            .await;
        });
        // The stored value is left as it was
        assert_eq!(
            settings.value(SettingsAccessorId::DisplayTimeoutMinutes),
            Some(stored)
        );
    }
}
