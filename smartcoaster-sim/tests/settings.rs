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

//! SIM-SET: changes each setting through the menu, restarts, and checks that it is kept and used.

mod common;

use common::{Menu, assert_near, calibrated_coaster, is_lit, load, number, restart};
use smartcoaster_sim::Coaster;
use smartcoaster_test_macros::req;

/// Clicks a setting that has a list of choices until it has this value. Each click goes on to the next choice.
#[track_caller]
fn choose(coaster: &mut Coaster, menu: &mut Menu, item: &str, setting: &str, value: &str) {
    for _ in 0..6 {
        menu.select(coaster, item);
        if coaster.get(&format!("setting get {setting}")) == value {
            return;
        }
    }
    panic!("{item} never becomes {value}");
}

/// In a screen with several fields, changes the highlighted one and goes on to the next.
#[track_caller]
fn enter(coaster: &mut Coaster, steps: i32) {
    coaster.click();
    coaster.turn(steps);
    coaster.click();
    coaster.turn(1);
}

/// The brightest part of any colour on the ring, over a second.
fn led_peak(coaster: &mut Coaster) -> u32 {
    let mut peak = 0;
    for _ in 0..10 {
        coaster.advance(0.1);
        for colour in coaster.get("led get").split(' ') {
            let colour = u32::from_str_radix(colour, 16).unwrap().to_be_bytes();
            peak = peak.max(colour.into_iter().max().unwrap().into());
        }
    }
    peak
}

/// The red, green and blue light of each LED, added up over the four frames in which parts of a light step are shown.
///
/// For a steady colour, this does not depend on the frame that it starts with. Then either every frame differs from the
/// one before, because the LEDs take turns, or all are the same.
fn led_light(coaster: &mut Coaster) -> Vec<[u32; 3]> {
    const FRAMES: usize = 4;
    // A frame lasts 4 or 5 of the steps of the simulated clock, which are 1 ms
    const LONGEST_FRAME_MS: usize = 5;
    let mut frames = vec![coaster.get("led get")];
    for _ in 0..FRAMES * LONGEST_FRAME_MS {
        coaster.advance(0.001);
        frames.push(coaster.get("led get"));
    }
    frames.dedup();
    if frames.len() == 1 {
        frames = vec![frames[0].clone(); FRAMES];
    }
    assert!(frames.len() >= FRAMES, "too few frames: {frames:?}");
    let mut light = vec![[0; 3]; 12];
    for frame in &frames[..FRAMES] {
        for (light, colour) in light.iter_mut().zip(frame.split(' ')) {
            let [_, colour @ ..] = u32::from_str_radix(colour, 16).unwrap().to_be_bytes();
            for (light, part) in light.iter_mut().zip(colour) {
                *light += u32::from(part);
            }
        }
    }
    light
}

#[test]
#[req("TGT-01", "TGT-03", "NVM-01")]
fn daily_target() {
    let mut coaster = calibrated_coaster("set-daily");
    let mut menu = Menu::new();
    menu.open(&mut coaster, "Drink Monitoring", "Target");
    // Five digits, the first of which is for 10,000
    coaster.turn(1);
    enter(&mut coaster, 3);
    enter(&mut coaster, 5);
    coaster.turn(2);
    coaster.click();
    assert_eq!(coaster.state(), "Settings");
    let target = coaster.get("setting get target-daily");

    menu.select(&mut coaster, "Daily Target Time");
    // From 21:00, the time until one is set
    enter(&mut coaster, -1);
    enter(&mut coaster, 30);
    coaster.click();
    assert_eq!(coaster.state(), "Settings");
    let time = coaster.get("setting get target-time");
    menu.leave(&mut coaster);
    assert_eq!((&*target, &*time), ("3500", "20:30:00"));

    restart(&mut coaster);
    assert_eq!(coaster.get("setting get target-daily"), target);
    assert_eq!(coaster.get("setting get target-time"), time);
    load(&mut coaster, 300.0);
    let status = coaster.values("status");
    assert_eq!((&*status["mode"], &*status["target"]), ("daily", "3500.0"));
    // From just after 08:00 until 20:30
    let rate = number(&status["target-rate"]);
    assert_near("the target rate", rate, 3500.0 / 12.5, 1.0);
}

#[test]
#[req("TGT-01", "NVM-01")]
fn hourly_target() {
    let mut coaster = calibrated_coaster("set-hourly");
    let mut menu = Menu::new();
    menu.open(&mut coaster, "Drink Monitoring", "Target type");
    assert_eq!(coaster.get("setting get target-type"), "1");
    menu.select(&mut coaster, "Target");
    // Four digits, the first of which is for 1,000
    coaster.turn(1);
    enter(&mut coaster, 2);
    enter(&mut coaster, 4);
    coaster.turn(1);
    coaster.click();
    assert_eq!(coaster.state(), "Settings");
    let target = coaster.get("setting get target-hourly");
    menu.leave(&mut coaster);
    assert_eq!(target, "240");

    restart(&mut coaster);
    assert_eq!(coaster.get("setting get target-type"), "1");
    assert_eq!(coaster.get("setting get target-hourly"), target);
    load(&mut coaster, 300.0);
    let status = coaster.values("status");
    assert_eq!(
        (&*status["mode"], &*status["target-rate"]),
        ("hourly", "240.0")
    );
}

#[test]
#[req("SET-04", "NVM-01")]
fn led_brightness() {
    let mut coaster = calibrated_coaster("set-leds");
    let mut peaks = Vec::new();
    let mut menu = Menu::new();
    for value in ["75", "128", "200", "255", "0"] {
        coaster.click();
        menu.select(&mut coaster, "Device & System");
        choose(
            &mut coaster,
            &mut menu,
            "LED Brightness",
            "led-brightness",
            value,
        );
        menu.leave(&mut coaster);
        restart(&mut coaster);
        menu = Menu::new();
        assert_eq!(coaster.get("setting get led-brightness"), value);
        peaks.push(led_peak(&mut coaster));
    }
    let off = peaks.pop();
    assert_eq!(off, Some(0));
    assert!(
        peaks[0] > 0 && peaks.is_sorted_by(|a, b| a < b),
        "{peaks:?}"
    );
}

#[test]
#[req("SET-04", "SET-06", "NVM-01")]
fn display_brightness() {
    let mut coaster = calibrated_coaster("set-display");
    let mut menu = Menu::new();
    for value in ["255", "0", "128"] {
        coaster.click();
        menu.select(&mut coaster, "Device & System");
        choose(
            &mut coaster,
            &mut menu,
            "Brightness",
            "display-brightness",
            value,
        );
        assert_eq!(coaster.value("display info", "contrast"), value);
        menu.leave(&mut coaster);
        restart(&mut coaster);
        menu = Menu::new();
        assert_eq!(coaster.get("setting get display-brightness"), value);
        assert_eq!(coaster.value("display info", "contrast"), value);
    }
}

/// Checks when the display turns off after the last input, and that turning the encoder turns it on again. The
/// highlight stays where it was.
#[track_caller]
fn check_timeout(coaster: &mut Coaster, minutes: &str) {
    coaster.advance(number(minutes) * 60.0 - 5.0);
    assert!(is_lit(coaster), "off before {minutes} minutes");
    coaster.advance(10.0);
    assert!(!is_lit(coaster), "still on after {minutes} minutes");
    coaster.turn(1);
    coaster.advance(0.5);
    assert!(is_lit(coaster), "not turned on again by the encoder");
}

#[test]
#[req("SET-07", "DSP-10", "NVM-01")]
fn display_timeout() {
    let mut coaster = calibrated_coaster("set-timeout");
    let mut menu = Menu::new();
    for minutes in ["10", "5"] {
        coaster.click();
        menu.select(&mut coaster, "Device & System");
        choose(
            &mut coaster,
            &mut menu,
            "Display timeout",
            "display-timeout",
            minutes,
        );
        check_timeout(&mut coaster, minutes);
        menu.leave(&mut coaster);
        restart(&mut coaster);
        menu = Menu::new();
        assert_eq!(coaster.get("setting get display-timeout"), minutes);

        coaster.click();
        assert_eq!(coaster.state(), "Settings");
        check_timeout(&mut coaster, minutes);
        restart(&mut coaster);
    }
}

#[test]
#[req("SET-15", "NVM-01")]
fn empty_limit() {
    let mut coaster = calibrated_coaster("set-empty-limit");
    let mut menu = Menu::new();
    menu.open(&mut coaster, "Device & System", "Empty up to");
    // Three digits, from 030, the limit until one is set
    coaster.turn(1);
    enter(&mut coaster, 1);
    enter(&mut coaster, 5);
    coaster.click();
    assert_eq!(coaster.state(), "Settings");
    menu.leave(&mut coaster);
    restart(&mut coaster);
    assert_eq!(coaster.get("setting get empty-limit"), "45");

    // 40 g are now taken for the empty coaster, so what is left of them after a fault is not a vessel
    for grams in [60.0, 40.0] {
        load(&mut coaster, grams);
    }
    coaster.send("fault scale on");
    load(&mut coaster, 25.0);
    coaster.send("fault scale off");
    coaster.advance(5.0);
    assert_eq!(coaster.value("status", "substate"), "VesselRemoved");
}

/// The figures on the monitoring screen are renewed every minute. That must not keep the display on.
#[test]
#[req("DSP-10")]
fn display_timeout_while_monitoring() {
    let mut coaster = calibrated_coaster("set-timeout-monitoring");
    coaster.send("setting set display-timeout 5");
    restart(&mut coaster);
    for grams in [500.0, 0.0, 350.0] {
        load(&mut coaster, grams);
        assert_eq!(coaster.state(), "Monitoring");
        assert!(is_lit(&mut coaster), "not turned on by {grams} g");
        // `load` takes 3 s
        coaster.advance(5.0 * 60.0 - 10.0);
        assert!(is_lit(&mut coaster), "off too early with {grams} g");
        coaster.advance(15.0);
        assert!(!is_lit(&mut coaster), "still on with {grams} g");
        coaster.advance(10.0 * 60.0);
        assert!(!is_lit(&mut coaster), "on again with {grams} g");
    }
    // The encoder also turns it on, and it goes off again
    coaster.turn(1);
    coaster.advance(0.5);
    check_timeout(&mut coaster, "5");
}

/// Leaves the coaster alone for longer than its timeout of 5 minutes.
#[track_caller]
fn let_it_time_out(coaster: &mut Coaster) {
    coaster.advance(5.0 * 60.0 + 10.0);
    assert!(!is_lit(coaster), "still on");
}

/// A coaster with a timeout of 5 minutes.
fn coaster_with_short_timeout(name: &str) -> Coaster {
    let mut coaster = calibrated_coaster(name);
    coaster.send("setting set display-timeout 5");
    restart(&mut coaster);
    coaster
}

#[test]
#[req("DSP-10")]
fn the_first_input_only_wakes_the_monitoring_screen() {
    let mut coaster = coaster_with_short_timeout("set-wake-monitoring");
    load(&mut coaster, 300.0);
    let layout = coaster.value("status", "layout");

    let_it_time_out(&mut coaster);
    coaster.turn(1);
    coaster.advance(1.0);
    assert!(is_lit(&mut coaster), "not turned on by a turn");
    assert_eq!(coaster.value("status", "layout"), layout);
    coaster.turn(1);
    coaster.advance(1.0);
    assert_ne!(coaster.value("status", "layout"), layout);

    let_it_time_out(&mut coaster);
    coaster.click();
    assert!(is_lit(&mut coaster), "not turned on by a press");
    assert_eq!(coaster.state(), "Monitoring");
    coaster.click();
    assert_eq!(coaster.state(), "Settings");
}

#[test]
#[req("DSP-10")]
fn the_first_input_only_wakes_the_settings() {
    let mut coaster = coaster_with_short_timeout("set-wake-settings");
    let mut menu = Menu::new();
    menu.open(&mut coaster, "Drink Monitoring", "Target type");
    let target_type = coaster.get("setting get target-type");
    let highlighted = coaster.screen();

    let_it_time_out(&mut coaster);
    coaster.click();
    assert_eq!(coaster.get("setting get target-type"), target_type);
    assert!(coaster.screen() == highlighted, "the screen has changed");
    let_it_time_out(&mut coaster);
    coaster.turn(1);
    coaster.advance(0.5);
    assert!(coaster.screen() == highlighted, "the highlight has moved");

    menu.click(&mut coaster);
    assert_ne!(coaster.get("setting get target-type"), target_type);
}

/// The application manager times the hold in test mode, not the screen.
#[test]
#[req("DSP-10", "SYS-02")]
fn a_hold_that_wakes_the_display_does_not_leave_test_mode() {
    let mut coaster = coaster_with_short_timeout("set-wake-test-mode");
    Menu::new().open(&mut coaster, "Device & System", "Test Mode");
    let_it_time_out(&mut coaster);
    for state in ["TestScreen", "Settings"] {
        coaster.send("btn hold 2100");
        coaster.advance(0.5);
        assert!(is_lit(&mut coaster));
        assert_eq!(coaster.state(), state);
    }
}

/// The application manager waits for the presses in calibration, not the screen.
#[test]
#[req("DSP-10", "WGH-02")]
fn the_first_input_only_wakes_calibration_and_its_error() {
    let mut coaster = coaster_with_short_timeout("set-wake-calibration");
    Menu::new().open(&mut coaster, "Device & System", "Calibration");
    let empty_step = coaster.screen();

    let_it_time_out(&mut coaster);
    coaster.click();
    coaster.advance(5.0);
    assert!(coaster.screen() == empty_step, "it has gone on");
    coaster.advance(4.0 * 60.0);
    coaster.click();
    coaster.advance(5.0);
    let mass_step = coaster.screen();
    assert!(mass_step != empty_step, "it has not gone on");
    // The step is activity, so the time starts again
    coaster.advance(4.0 * 60.0);
    assert!(is_lit(&mut coaster), "off 4 minutes after a step");

    let_it_time_out(&mut coaster);
    coaster.click();
    coaster.advance(5.0);
    assert!(coaster.screen() == mass_step, "it has gone on");

    // There is no mass, so this is an error
    coaster.click();
    coaster.advance(5.0);
    assert_eq!(coaster.state(), "ErrorScreenWithMessage");
    let error = coaster.screen();
    for turns in [true, false] {
        let_it_time_out(&mut coaster);
        if turns {
            coaster.turn(1);
            coaster.advance(0.5);
        } else {
            coaster.click();
        }
        assert!(coaster.screen() == error, "the error is not shown again");
    }
}

#[test]
#[req("DSP-08", "NVM-01")]
fn monitoring_screen() {
    let mut coaster = calibrated_coaster("set-layout");
    load(&mut coaster, 300.0);
    coaster.turn(2);
    coaster.advance(1.0);
    let chosen = coaster.value("status", "layout");
    assert_eq!(chosen, "3");
    restart(&mut coaster);
    load(&mut coaster, 300.0);
    assert_eq!(coaster.value("status", "layout"), chosen);
}

#[test]
#[req("SET-05")]
fn the_settings_open_at_the_first_item() {
    let mut coaster = calibrated_coaster("set-open");
    coaster.click();
    assert_eq!(coaster.state(), "Settings");
    coaster.advance(0.5);
    let first_item = coaster.screen();
    // To Exit
    coaster.turn(3);
    coaster.click();
    assert_eq!(coaster.state(), "Monitoring");
    coaster.click();
    assert_eq!(coaster.state(), "Settings");
    coaster.advance(0.5);
    assert!(coaster.screen() == first_item, "not at the first item");
}

#[test]
#[req("DSP-02", "DSP-08")]
fn monitoring_screen_after_quick_turning() {
    let mut coaster = calibrated_coaster("set-layout-quickly");
    load(&mut coaster, 300.0);
    coaster.turn_speed = 50;
    coaster.turn(12);
    coaster.turn(-14);
    coaster.advance(1.0);
    assert_eq!(coaster.value("status", "layout"), "4");
    restart(&mut coaster);
    load(&mut coaster, 300.0);
    assert_eq!(coaster.value("status", "layout"), "4");
}

/// Changes the target type this many times in one visit to the settings, then turns the encoder for a while.
fn turn_after_target_type_changes(test: &str, changes: usize) {
    let mut coaster = calibrated_coaster(test);
    let mut menu = Menu::new();
    menu.open(&mut coaster, "Drink Monitoring", "Target type");
    for _ in 1..changes {
        coaster.advance(1.0);
        menu.click(&mut coaster);
    }
    for _ in 0..30 {
        menu.turn(&mut coaster, 1);
        coaster.advance(0.2);
    }
    let before = coaster.screen();
    menu.turn(&mut coaster, 1);
    coaster.advance(0.5);
    assert_ne!(coaster.screen(), before, "input is ignored");
}

#[test]
fn input_works_after_a_target_type_change() {
    turn_after_target_type_changes("set-type-once", 1);
}

#[test]
#[req("MON-09")]
fn input_works_after_three_target_type_changes() {
    turn_after_target_type_changes("set-type-often", 3);
}

/// Takes a drink of 150 g after 10 minutes, with or without the settings open. Gives the monitoring screen after it.
fn screen_after_a_drink(test: &str, settings_open: bool) -> Vec<u8> {
    let mut coaster = calibrated_coaster(test);
    load(&mut coaster, 500.0);
    let mut menu = Menu::new();
    if settings_open {
        coaster.click();
        assert_eq!(coaster.state(), "Settings");
    }
    coaster.advance(600.0);
    load(&mut coaster, 0.0);
    load(&mut coaster, 350.0);
    if settings_open {
        menu.leave(&mut coaster);
    }
    coaster.advance(1.0);
    let status = coaster.values("status");
    assert_eq!(status["state"], "Monitoring");
    assert_near("the total", number(&status["total"]), 150.0, 1.0);
    assert_near("the last hour", number(&status["last-hour"]), 150.0, 1.0);
    coaster.screen()
}

#[test]
#[req("MON-09")]
fn a_drink_with_the_settings_open_is_shown_afterwards() {
    let expected = screen_after_a_drink("set-drink-monitoring", false);
    let screen = screen_after_a_drink("set-drink-settings", true);
    assert!(screen == expected, "the drink is not on the screen");
}

/// The drink monitor does not answer while it waits for a steady weight.
#[test]
#[req("LED-01")]
fn leds_show_progress_after_the_settings_with_an_unsteady_weight() {
    let mut coaster = calibrated_coaster("set-leds-unsteady");
    load(&mut coaster, 400.0);
    coaster.click();
    let settings = led_light(&mut coaster);
    assert_eq!(settings, vec![settings[0]; 12], "not a steady colour");
    // About 320 g either way
    coaster.send("weight noise 8000");
    coaster.advance(5.0);
    assert_eq!(led_light(&mut coaster), settings);
    Menu::new().leave(&mut coaster);
    let light = led_light(&mut coaster);
    assert!(
        light.iter().any(|led| *led != light[0]),
        "the LEDs do not show progress: {light:?}"
    );
}

#[test]
#[req("MON-09")]
fn a_drink_in_test_mode_is_counted() {
    let mut coaster = calibrated_coaster("set-drink-test-mode");
    load(&mut coaster, 500.0);
    let mut menu = Menu::new();
    menu.open(&mut coaster, "Device & System", "Test Mode");
    assert_eq!(coaster.state(), "TestScreen");
    coaster.advance(60.0);
    load(&mut coaster, 0.0);
    load(&mut coaster, 350.0);
    coaster.send("btn hold 2100");
    menu.leave(&mut coaster);
    coaster.advance(1.0);
    assert_near(
        "the total",
        number(&coaster.value("status", "total")),
        150.0,
        1.0,
    );
}
