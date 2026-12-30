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

//! UI-MENU: every page, highlighted item and option of the settings menu matches its reference image. SET-03 to SET-05.

mod common;

use common::MemorySettings;
use common::golden::Golden;
use common::screens::{BUILD_INFO, Screens, with_screens};
use smartcoaster_core::application::application_state::ApplicationState;
use smartcoaster_test_macros::req;

/// Highlights each item in turn, and shows every option of the items that have them. Ends at the last item.
async fn add_page(golden: &mut Golden, screens: &Screens, page: &str, items: &[(&str, &[&str])]) {
    for (index, (item, options)) in items.iter().enumerate() {
        if index > 0 {
            screens.input("+").await;
        }
        if options.is_empty() {
            golden.add(format!("{page}-{item}"), &screens.frame().await);
        }
        for option in *options {
            golden.add(format!("{page}-{item}-{option}"), &screens.frame().await);
            screens.input(".").await;
        }
    }
}

#[test]
#[req("SET-03", "SET-04", "SET-05")]
fn menu_screens_match_their_references() {
    let mut golden = Golden::new("menu");
    with_screens(&MemorySettings::default(), BUILD_INFO, async |screens| {
        screens.state(ApplicationState::Settings).await;
        let settings: [(&str, &[&str]); 4] = [
            ("drink-monitoring", &[]),
            ("device-and-system", &[]),
            ("about", &[]),
            ("exit", &[]),
        ];
        add_page(&mut golden, &screens, "settings", &settings).await;

        // Round to the first item, and in
        screens.input("+.").await;
        let drink_monitoring: [(&str, &[&str]); 5] = [
            ("target-type", &["daily", "hourly"]),
            ("target", &[]),
            ("daily-target-time", &[]),
            ("clear-logged-data", &[]),
            ("back", &[]),
        ];
        add_page(&mut golden, &screens, "drink", &drink_monitoring).await;

        // Back, then to the second item, and in. One more turn, because the page opens on a heading (issue #37)
        screens.input(".+.+").await;
        // The options start from the ones used when nothing is stored
        let device_and_system: [(&str, &[&str]); 8] = [
            ("led-brightness", &["medium", "high", "max", "off", "low"]),
            ("brightness", &["medium", "high", "low"]),
            ("display-timeout", &["30", "60", "5", "10", "15"]),
            ("set-date-time", &[]),
            ("calibration", &[]),
            ("test-mode", &[]),
            ("heap-status", &[]),
            ("back", &[]),
        ];
        add_page(&mut golden, &screens, "device", &device_and_system).await;
    });
    golden.check();
}
