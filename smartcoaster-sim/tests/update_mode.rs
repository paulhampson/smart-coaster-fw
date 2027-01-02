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

//! SIM-SET, in part: update mode is started through the menu. BOOT-09.

mod common;

use common::{Menu, calibrated_coaster, new_coaster, restart};
use smartcoaster_sim::{Coaster, Failure};
use smartcoaster_test_macros::req;

/// Clicks on "Yes", and gives the coaster time to start update mode. It then restarts, and the connection can close before
/// a reply arrives (DR-0078).
#[track_caller]
fn start_update_mode(coaster: &mut Coaster) {
    match coaster.commands.send("btn click") {
        Ok(_) | Err(Failure::Closed) => {}
        Err(failure) => panic!("{failure:?} during the click. Log:\n{}", coaster.log()),
    }
    let _ = coaster.commands.send("sim advance 1");
}

#[test]
#[req("BOOT-09", "NVM-01")]
fn update_mode_is_started_through_the_menu() {
    let mut coaster = calibrated_coaster("update-mode");
    let mut menu = Menu::new();
    menu.open(&mut coaster, "Device & System", "Update Mode");
    assert_eq!(coaster.state(), "ConfirmationScreen");

    // "No" is highlighted first, and changes nothing
    coaster.click();
    assert_eq!(coaster.state(), "Settings");
    coaster.advance(5.0);
    assert_eq!(coaster.state(), "Settings");
    assert!(!coaster.update_mode_was_started());

    // A setting changed just before is kept
    let before = coaster.get("setting get display-timeout");
    menu.select(&mut coaster, "Display timeout");
    let changed = coaster.get("setting get display-timeout");
    assert_ne!(changed, before);
    menu.select(&mut coaster, "Update Mode");
    coaster.turn(1);
    start_update_mode(&mut coaster);
    restart(&mut coaster);
    assert!(coaster.update_mode_was_started());
    assert_eq!(coaster.state(), "Monitoring");
    assert_eq!(coaster.get("setting get display-timeout"), changed);
    assert!(coaster.send("errors").is_empty());
}

/// A new coaster first measures the noise of its scale, so the drink monitor waits longest for a steady weight. Issue #128.
#[test]
#[req("BOOT-09", "SET-04")]
fn no_input_is_lost_just_after_the_first_start() {
    let mut coaster = new_coaster("update-mode-at-start");
    // Until the wait screen appears, input is ignored on purpose
    coaster.advance(0.3);
    Menu::new().open(&mut coaster, "Device & System", "Update Mode");
    coaster.turn(1);
    start_update_mode(&mut coaster);
    assert!(coaster.update_mode_was_started(), "{}", coaster.log());
}
