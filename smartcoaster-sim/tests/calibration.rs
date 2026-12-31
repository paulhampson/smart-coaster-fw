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

//! SIM-CAL: calibrates through the screens, with a scale that is a little noisy.

mod common;

use common::{
    EMPTY, LOADED, Menu, assert_near, calibrated_coaster, load, new_coaster, number, restart,
};
use smartcoaster_sim::Coaster;
use smartcoaster_test_macros::req;

/// Weighs in test mode, with raw readings so that the coaster's own calibration has to be right.
fn check_masses(coaster: &mut Coaster) {
    let mut menu = Menu::new();
    menu.open(coaster, "Device & System", "Test Mode");
    for grams in [0, 250, 500, 1000] {
        let counts = EMPTY + (LOADED - EMPTY) / 500 * grams;
        coaster.send(&format!("weight raw {counts}"));
        coaster.advance(2.0);
        let weight = number(&coaster.value("status", "weight"));
        assert_near(&format!("{grams} g"), weight, grams.into(), 1.0);
    }
}

#[test]
#[req("WGH-02", "WGH-04")]
fn a_calibrated_coaster_weighs_right_also_after_a_restart() {
    let mut coaster = new_coaster("calibration");
    coaster.send(&format!("weight raw {EMPTY}"));
    coaster.send("weight noise 40");
    coaster.advance(5.0);
    Menu::new().open(&mut coaster, "Device & System", "Calibration");
    assert_eq!(coaster.state(), "Calibration");
    let empty_step = coaster.screen();
    coaster.click();
    coaster.advance(5.0);
    assert_ne!(coaster.screen(), empty_step, "it does not ask for the mass");
    coaster.send(&format!("weight raw {LOADED}"));
    coaster.advance(2.0);
    coaster.click();
    coaster.advance(5.0);
    assert_eq!(coaster.state(), "Settings");

    let stored = ["tare", "gradient", "noise-bits"].map(|name| format!("setting get {name}"));
    let before = stored.each_ref().map(|command| coaster.get(command));
    assert!(before.iter().all(|value| value != "unset"), "{before:?}");
    for _ in 0..2 {
        coaster.restart();
        coaster.send("weight noise 40");
        coaster.advance(3.0);
        check_masses(&mut coaster);
    }
    assert_eq!(stored.each_ref().map(|c| coaster.get(c)), before);
}

#[test]
#[req("WGH-02", "WGH-04", "WGH-05")]
fn calibrating_with_no_mass_is_an_error_and_keeps_the_calibration() {
    let mut coaster = calibrated_coaster("calibration-no-mass");
    let stored = ["tare", "gradient", "noise-bits"].map(|name| format!("setting get {name}"));
    let before = stored.each_ref().map(|command| coaster.get(command));
    Menu::new().open(&mut coaster, "Device & System", "Calibration");
    // Twice, so that the second press comes during "Please wait"
    coaster.click();
    coaster.click();
    coaster.advance(5.0);
    assert_eq!(coaster.state(), "Calibration");
    coaster.advance(60.0);
    assert_eq!(coaster.state(), "Calibration", "it did not wait");

    coaster.click();
    coaster.advance(5.0);
    assert_eq!(coaster.state(), "ErrorScreenWithMessage");
    let status = coaster.send("status");
    assert!(status.contains(&"message=Scale calibration failed".to_string()));
    assert_eq!(stored.each_ref().map(|c| coaster.get(c)), before);

    restart(&mut coaster);
    load(&mut coaster, 500.0);
    check_masses(&mut coaster);
}
