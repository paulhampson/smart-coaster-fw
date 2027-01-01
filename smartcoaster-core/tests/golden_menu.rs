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
use common::golden::{Golden, pixels};
use common::screens::{BUILD_INFO, Screens, with_screens};
use smartcoaster_core::application::application_state::ApplicationState;
use smartcoaster_core::hmi::screens::settings_screens::about::BuildInfo;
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
#[req("SET-03", "SET-04", "SET-05", "SET-15", "NVM-08", "BOOT-09")]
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

        // Back, then to the second item, and in
        screens.input(".+.").await;
        // The options start from the ones used when nothing is stored
        let device_and_system: [(&str, &[&str]); 12] = [
            ("led-brightness", &["medium", "high", "max", "off", "low"]),
            ("brightness", &["medium", "high", "low"]),
            ("display-timeout", &["30", "60", "5", "10", "15"]),
            ("set-date-time", &[]),
            ("calibration", &[]),
            ("empty-limit", &[]),
            ("test-mode", &[]),
            ("heap-status", &[]),
            ("error-log", &[]),
            ("clear-error-log", &[]),
            ("update-mode", &[]),
            ("back", &[]),
        ];
        add_page(&mut golden, &screens, "device", &device_and_system).await;
    });

    // Bootloaders up to release v2026.1.0 do not give their version, and do not get Update Mode
    let old_bootloader = BuildInfo {
        bootloader_version: None,
        ..BUILD_INFO
    };
    with_screens(
        &MemorySettings::default(),
        old_bootloader,
        async |screens| {
            screens.state(ApplicationState::Settings).await;
            // In, and round to the last item
            screens.input("+.-").await;
            golden.add("device-back-old-bootloader", &screens.frame().await);
        },
    );
    golden.check();
}

/// Opens the settings from the monitoring screen, as a press there does.
async fn open(screens: &Screens) {
    screens.state(ApplicationState::Monitoring).await;
    screens.state(ApplicationState::Settings).await;
}

#[test]
#[req("SET-05")]
fn the_menu_opens_at_the_first_item() {
    with_screens(&MemorySettings::default(), BUILD_INFO, async |screens| {
        open(&screens).await;
        let first_item = pixels(&screens.frame().await);
        // Exit, and an item of another page
        for inputs in ["+++.", "+.+"] {
            screens.input(inputs).await;
            assert!(pixels(&screens.frame().await) != first_item);
            open(&screens).await;
            let opened = pixels(&screens.frame().await);
            assert!(
                opened == first_item,
                "not at the first item, after {inputs}"
            );
        }
    });
}

#[test]
#[req("SET-04")]
fn the_highlight_stays_where_it_was_after_another_screen() {
    with_screens(&MemorySettings::default(), BUILD_INFO, async |screens| {
        open(&screens).await;
        // Heap Status
        screens.input("+.----").await;
        let before = pixels(&screens.frame().await);
        screens.input(".").await;
        screens.state(ApplicationState::HeapStatus).await;
        screens.state(ApplicationState::Settings).await;
        assert!(pixels(&screens.frame().await) == before);
    });
}

#[test]
#[req("SET-04")]
fn back_highlights_the_page_that_was_open() {
    with_screens(&MemorySettings::default(), BUILD_INFO, async |screens| {
        open(&screens).await;
        screens.input("+").await;
        let before = pixels(&screens.frame().await);
        // In, round to Back, and out
        screens.input(".-.").await;
        assert!(pixels(&screens.frame().await) == before);
    });
}

/// The items of Device & System. The three headings are not among them.
const DEVICE_AND_SYSTEM_ITEMS: usize = 12;

#[test]
#[req("SET-04")]
fn every_turn_moves_the_highlight() {
    with_screens(&MemorySettings::default(), BUILD_INFO, async |screens| {
        open(&screens).await;
        screens.input("+.").await;
        let first_item = pixels(&screens.frame().await);
        let mut down = vec![first_item.clone()];
        for _ in 1..DEVICE_AND_SYSTEM_ITEMS {
            screens.input("+").await;
            let screen = pixels(&screens.frame().await);
            assert!(!down.contains(&screen), "turn {} does nothing", down.len());
            down.push(screen);
        }
        screens.input("+").await;
        let round = pixels(&screens.frame().await);
        assert!(
            round == first_item,
            "the last item does not lead to the first"
        );
        for (index, screen) in down.iter().enumerate().rev() {
            screens.input("-").await;
            let up = pixels(&screens.frame().await);
            assert!(up == *screen, "turning back does not stop at item {index}");
        }
    });
}
