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

//! SIM-ERR: the scale and the clock fail while the coaster is in use.

mod common;

use common::{Menu, assert_near, calibrated_coaster, load, number, restart};
use smartcoaster_sim::Coaster;
use smartcoaster_test_macros::req;

const SCALE_MESSAGE: &str = "Scale reading failed. Restart device";

/// Opens the settings, and the About screen from there, then goes back to monitoring.
#[track_caller]
fn check_input(coaster: &mut Coaster, menu: &mut Menu) {
    if coaster.state() == "Monitoring" {
        coaster.click();
    }
    assert_eq!(coaster.state(), "Settings");
    if !menu.is_main() {
        menu.select(coaster, "Back");
    }
    menu.select(coaster, "About");
    assert_eq!(coaster.state(), "AboutScreen");
    coaster.click();
    assert_eq!(coaster.state(), "Settings");
    menu.leave(coaster);
}

#[track_caller]
fn check_drink(coaster: &mut Coaster, amount: f64) {
    load(coaster, 400.0);
    let before = number(&coaster.value("status", "total"));
    load(coaster, 0.0);
    load(coaster, 400.0 - amount);
    let total = number(&coaster.value("status", "total"));
    assert_near("the drink", total - before, amount, 0.5);
}

#[test]
#[req("WGH-05", "LED-02")]
fn scale_fault_while_monitoring() {
    let mut coaster = calibrated_coaster("scale-monitoring");
    check_drink(&mut coaster, 150.0);
    let working = coaster.screen();
    coaster.send("fault scale on");
    coaster.advance(5.0);
    let status = coaster.values("status");
    assert_eq!(status["substate"], "Error");
    assert!(
        coaster
            .send("status")
            .contains(&format!("message={SCALE_MESSAGE}"))
    );
    assert_ne!(coaster.screen(), working, "the message is not shown");
    check_leds_are_red(&mut coaster);
    check_input(&mut coaster, &mut Menu::new());
    coaster.advance(1.0);
    check_leds_are_red(&mut coaster);

    // Restarting is how the message says to recover
    coaster.send("fault scale off");
    restart(&mut coaster);
    assert_near(
        "total after the restart",
        number(&coaster.value("status", "total")),
        150.0,
        0.5,
    );
    check_drink(&mut coaster, 100.0);
}

#[test]
#[req("WGH-05")]
fn scale_fault_as_a_vessel_is_lifted() {
    let mut coaster = calibrated_coaster("scale-lifted");
    load(&mut coaster, 400.0);
    // Fails before the new weight is steady
    coaster.send("weight set 0");
    coaster.advance(0.5);
    coaster.send("fault scale on");
    coaster.advance(5.0);
    assert_eq!(coaster.value("status", "substate"), "Error");
    // More input than the application channel has room for
    coaster.turn(30);
    coaster.click();
    check_input(&mut coaster, &mut Menu::new());

    // The message is sent once, so it does not keep the display on
    coaster.advance(31.0 * 60.0);
    assert!(coaster.screen().iter().all(|pixel| *pixel == 0));
}

#[test]
#[req("WGH-05", "MON-03", "DSP-17")]
fn a_drink_during_a_scale_fault() {
    let mut coaster = calibrated_coaster("scale-drink");
    load(&mut coaster, 400.0);
    coaster.send("fault scale on");
    coaster.advance(5.0);
    load(&mut coaster, 0.0);
    load(&mut coaster, 250.0);
    assert_eq!(coaster.value("status", "substate"), "Error");
    coaster.send("fault scale off");
    coaster.advance(5.0);
    assert_eq!(coaster.value("status", "substate"), "VesselPlaced");
    let total = number(&coaster.value("status", "total"));
    assert_near("the drink", total, 150.0, 0.5);

    // Until a vessel is placed normally
    assert!(is_warning_shown(&mut coaster));
    load(&mut coaster, 0.0);
    assert!(is_warning_shown(&mut coaster));
    load(&mut coaster, 250.0);
    assert!(!is_warning_shown(&mut coaster));
}

/// Whether anything is between the date and the time in the status bar.
#[track_caller]
fn is_warning_shown(coaster: &mut Coaster) -> bool {
    let screen = coaster.screen();
    let mut bar = screen.chunks(128).take(10);
    bar.any(|row| row[62..96].contains(&1))
}

#[test]
#[req("WGH-05")]
fn scale_fault_in_settings() {
    let mut coaster = calibrated_coaster("scale-settings");
    load(&mut coaster, 400.0);
    coaster.click();
    let mut menu = Menu::new();
    menu.select(&mut coaster, "Drink Monitoring");
    coaster.send("fault scale on");
    coaster.advance(5.0);
    check_input(&mut coaster, &mut menu);
    coaster.advance(1.0);
    assert_eq!(coaster.value("status", "substate"), "Error");
}

#[test]
#[req("WGH-05")]
fn scale_fault_in_test_mode() {
    let mut coaster = calibrated_coaster("scale-test-mode");
    Menu::new().open(&mut coaster, "Device & System", "Test Mode");
    coaster.send("fault scale on");
    coaster.advance(2.0);
    check_error_screen(&mut coaster, "Scale reading failed");
}

#[test]
#[req("WGH-05")]
fn scale_fault_while_calibrating() {
    // While it measures the empty scale, then while it measures the mass
    for (step, presses) in [("empty", 0), ("mass", 1)] {
        let mut coaster = calibrated_coaster(&format!("scale-calibrating-{step}"));
        Menu::new().open(&mut coaster, "Device & System", "Calibration");
        for _ in 0..presses {
            coaster.click();
            coaster.advance(5.0);
        }
        assert_eq!(coaster.state(), "Calibration");
        coaster.send("fault scale on");
        coaster.click();
        coaster.advance(5.0);
        check_error_screen(&mut coaster, "Scale calibration failed");
    }
}

/// The error screen stays until a restart, after which the coaster works again.
#[track_caller]
fn check_error_screen(coaster: &mut Coaster, message: &str) {
    assert_eq!(coaster.state(), "ErrorScreenWithMessage");
    let status = coaster.send("status");
    assert!(
        status.contains(&format!("message={message}")),
        "status is {status:?}"
    );
    assert!(coaster.screen().contains(&1), "the screen is empty");
    check_leds_are_red(coaster);
    coaster.send("fault scale off");
    restart(coaster);
    check_drink(coaster, 100.0);
}

/// Every LED shows the same pure red, to within one step. A progress pattern has other colours in it, and differs round the ring.
#[track_caller]
fn check_leds_are_red(coaster: &mut Coaster) {
    // A pulse is dark for a moment, so look at the brightest of a few frames
    let frames = (0..6).map(|_| {
        coaster.advance(0.05);
        coaster.get("led get")
    });
    let colours = frames.max().unwrap();
    let leds = colours
        .split(' ')
        .map(|led| u32::from_str_radix(led, 16).unwrap());
    let leds: Vec<u32> = leds.collect();
    // Parts of a step are shown by changing between two steps, at different times on different LEDs
    let (darkest, brightest) = (*leds.iter().min().unwrap(), *leds.iter().max().unwrap());
    assert!(
        leds.iter().all(|led| led & 0xFFFF == 0)
            && brightest > 0
            && brightest - darkest <= 0x01_0000,
        "the LEDs are not red: {colours}"
    );
}

#[test]
fn clock_fault_while_monitoring() {
    let mut coaster = calibrated_coaster("clock-monitoring");
    coaster.send("fault rtc on");
    coaster.advance(60.0);
    let stopped = coaster.get("rtc get");
    coaster.advance(60.0);
    assert_eq!(coaster.get("rtc get"), stopped);
    check_drink(&mut coaster, 150.0);
    check_input(&mut coaster, &mut Menu::new());

    coaster.send("fault rtc off");
    coaster.advance(5.0);
    let time = coaster.get("rtc get");
    assert!(time.as_str() > "2026-03-14T08:02:00", "the time is {time}");
    check_drink(&mut coaster, 100.0);
}

#[test]
fn clock_fault_in_settings() {
    let mut coaster = calibrated_coaster("clock-settings");
    load(&mut coaster, 400.0);
    let mut menu = Menu::new();
    menu.open(&mut coaster, "Device & System", "Set Date/Time");
    coaster.send("fault rtc on");
    coaster.advance(5.0);
    assert_eq!(coaster.state(), "SetSystemDateTime");
    // Back from the first field are "Cancel" and "Save"
    coaster.turn(-2);
    coaster.click();
    check_input(&mut coaster, &mut menu);
    coaster.send("fault rtc off");
    coaster.advance(5.0);
    let time = coaster.get("rtc get");
    assert!(
        ("2026-03-14T08:00:10".."2026-03-14T08:01:00").contains(&time.as_str()),
        "the time is {time}"
    );
}

#[test]
fn clock_fault_while_calibrating() {
    let mut coaster = calibrated_coaster("clock-calibrating");
    let mut menu = Menu::new();
    menu.open(&mut coaster, "Device & System", "Calibration");
    coaster.send("fault rtc on");
    coaster.click();
    coaster.advance(5.0);
    coaster.send("weight set 500");
    coaster.advance(1.0);
    coaster.click();
    coaster.advance(5.0);
    check_input(&mut coaster, &mut menu);
    let gradient = number(&coaster.get("setting get gradient"));
    assert_near("the gradient", gradient, 0.04, 0.0001);
}
