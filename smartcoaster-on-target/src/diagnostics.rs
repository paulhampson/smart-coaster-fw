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

//! The test of test mode and of the screens with the memory in use and the versions.

use crate::clock::{TIME_IN_IMAGES, clock, set_clock, with_own_clock};
use crate::coaster::Coaster;
use crate::menu::{menu, open_system_menu};
use crate::reference::reference;
use crate::screen_text::read_row;
use crate::suite::wait_until_started;
use crate::weighing::use_exact_calibration;
use chrono::NaiveDateTime;
use std::time::Duration;

/// How many characters fit in a row, and how many beside the arrows of the About screen.
const COLUMNS: usize = 21;
const ABOUT_COLUMNS: usize = 20;

/// HT-17
pub fn diagnostic_screens(coaster: &mut Coaster) -> Result<(), String> {
    wait_until_started(coaster)?;
    with_own_clock(coaster, |coaster| {
        set_clock(coaster, TIME_IN_IMAGES)?;
        use_exact_calibration(coaster)?;
        open_system_menu(coaster)?;
        test_mode(coaster)?;
        heap_screen(coaster)?;

        let [back, device, about] = menu![
            "device-back",
            "settings-device-and-system",
            "settings-about"
        ];
        coaster.step("enc 4", &back)?;
        coaster.step("btn click", &device)?;
        coaster.step("enc 1", &about)?;
        coaster.send("btn click")?;
        about_screen(coaster)?;
        coaster.step("btn click", &about)
    })
}

/// Reads rows of text until they are as they should be. Gives them, or says what they were last.
fn wait_for_rows(
    coaster: &mut Coaster,
    name: &str,
    tops: &[usize],
    columns: usize,
    is_right: impl Fn(&[String]) -> bool,
) -> Result<Vec<String>, String> {
    let end = coaster.time() + Duration::from_secs(5);
    loop {
        let screen = coaster.screen()?;
        let rows = tops.iter().map(|top| {
            read_row(&screen.pixels, *top, columns).unwrap_or_else(|| "(not text)".into())
        });
        let rows: Vec<_> = rows.collect();
        if is_right(&rows) {
            coaster.save_screen(name)?;
            return Ok(rows);
        }
        if coaster.time() > end {
            coaster.save_screen(name)?;
            return Err(format!("the {name} screen has the wrong text: {rows:?}"));
        }
        coaster.pause(Duration::from_millis(50))?;
    }
}

fn expect_state(coaster: &mut Coaster, wanted: &str, when: &str) -> Result<(), String> {
    let state = coaster.value("status", "state")?;
    if state != wanted {
        return Err(format!("{when}: the state is {state} and not {wanted}"));
    }
    Ok(())
}

/// From the first item of the menu to Test Mode.
fn test_mode(coaster: &mut Coaster) -> Result<(), String> {
    /// The top of the row with the date and time, which go on
    const CLOCK: usize = 40;
    let [item] = menu!["device-test-mode"];
    coaster.send("weight set 312.4")?;
    coaster.step("enc 6", &item)?;
    coaster.send("btn click")?;
    for command in ["enc 2", "enc -1"] {
        coaster.send(command)?;
    }
    let used = reference!("settings", "test-mode-used", 0..CLOCK);
    coaster.step("btn click", &used)?;
    let weight = coaster.value("status", "weight")?;
    if weight != "312.4" {
        return Err(format!("the weight is {weight} by command, not 312.4"));
    }

    let screen = coaster.screen()?;
    let now = clock(coaster)?;
    let row =
        read_row(&screen.pixels, CLOCK, COLUMNS).ok_or("the clock on the screen is not text")?;
    let shown = NaiveDateTime::parse_from_str(&row, "%Y-%m-%d %H:%M:%S");
    let shown = shown.map_err(|_| format!("the clock on the screen is {row}"))?;
    if (now - shown).num_seconds().abs() > 2 {
        return Err(format!(
            "the screen shows {shown}, and the clock gives {now}"
        ));
    }

    coaster.send("btn hold 1500")?;
    coaster.pause(Duration::from_millis(500))?;
    expect_state(coaster, "TestScreen", "after a hold of 1.5 s")?;
    coaster.step("btn hold 2100", &item)
}

/// From Test Mode to the item after it.
fn heap_screen(coaster: &mut Coaster) -> Result<(), String> {
    let [item] = menu!["device-heap-status"];
    coaster.step("enc 1", &item)?;
    coaster.send("btn click")?;
    let number = |coaster: &mut Coaster, name| {
        let value = coaster.value("mem", name)?;
        let number = value.parse::<usize>();
        number.map_err(|_| format!("{name} is {value}"))
    };
    let used = number(coaster, "heap-used")?;
    let size = number(coaster, "heap-size")?;
    let wanted = [
        format!("Used: {used} bytes"),
        format!("Free: {} bytes", size - used),
        "Press button to".into(),
        "return to menu".into(),
    ];
    let rows = wait_for_rows(coaster, "heap", &[0, 16, 32, 42], COLUMNS, |rows| {
        rows == wanted
    });
    rows.map_err(|e| format!("{e}, not {wanted:?}"))?;
    coaster.note(format!(
        "heap in use: {used} of {size} bytes, on the screen and by command"
    ));
    coaster.step("btn click", &item)
}

fn about_screen(coaster: &mut Coaster) -> Result<(), String> {
    const TOPS: [usize; 6] = [1, 11, 21, 31, 41, 51];
    let package = coaster.value("version", "package")?;
    let version = coaster.value("version", "version")?;
    let bootloader = coaster.value("version", "bootloader")?;
    let commit = coaster.value("version", "commit")?;
    let wanted = [
        format!("Pkg: {package}"),
        format!("App: {version}"),
        format!("Boot: {bootloader}"),
        format!("Commit: {commit}"),
    ];
    let tag = format!("Tag: v{package}");
    let rows = wait_for_rows(coaster, "about", &TOPS, ABOUT_COLUMNS, |rows| {
        let [versions @ .., commit, tag_row, licence] = rows else {
            return false;
        };
        versions == &wanted[..3]
            // A + means that the build had changes that were not committed
            && commit.strip_suffix('+').unwrap_or(commit) == wanted[3]
            && (*tag_row == tag || tag_row == "No tag" || tag_row.is_empty())
            && licence == "License: GPL-3.0"
    });
    let rows = rows.map_err(|e| format!("{e}, not {wanted:?}"))?;
    coaster.note(format!("About: {}", rows.join(", ")));

    coaster.send("enc 1")?;
    repository(coaster, TOPS[5])
}

/// The address is too long for its row, so it moves. Both of its ends must be seen, and nothing else.
fn repository(coaster: &mut Coaster, top: usize) -> Result<(), String> {
    const LINE: &str = "Repository: https://github.com/paulhampson/smart-coaster-fw";
    let wanted = [&LINE[..ABOUT_COLUMNS], &LINE[LINE.len() - 16..]];
    let mut is_seen = [false; 2];
    let first = coaster.time() + Duration::from_secs(1);
    let end = coaster.time() + Duration::from_secs(40);
    while is_seen != [true; 2] {
        let screen = coaster.screen()?;
        let row =
            read_row(&screen.pixels, top, ABOUT_COLUMNS).unwrap_or_else(|| "(not text)".into());
        // At first, the line before it can still be there
        if coaster.time() > first && !LINE.contains(row.as_str()) {
            return Err(format!("the last line of About shows {row}"));
        }
        for (seen, wanted) in is_seen.iter_mut().zip(wanted) {
            *seen |= row.contains(wanted);
        }
        if coaster.time() > end {
            return Err("the repository address is not shown to its end".into());
        }
        coaster.pause(Duration::from_millis(50))?;
    }
    Ok(())
}
