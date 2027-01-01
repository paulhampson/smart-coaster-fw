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

//! SIM-ERR, in part: errors are still in the error log after a restart, and can be read and cleared through the menu.

mod common;

use common::golden::Golden;
use common::{Menu, calibrated_coaster, restart};
use smartcoaster_sim::Coaster;
use smartcoaster_test_macros::req;

/// The errors, without their times and the seconds that the restarts take.
fn errors(coaster: &mut Coaster) -> Vec<String> {
    let lines = coaster.send("errors");
    let without_times = lines.iter().map(|line| {
        let words = line.split(' ').filter(|word| !word.contains("=2026"));
        words.collect::<Vec<_>>().join(" ")
    });
    without_times.collect()
}

#[test]
#[req("NVM-08")]
fn errors_are_read_after_a_restart_and_cleared_through_the_menu() {
    let mut golden = Golden::new("error-log");
    let mut coaster = calibrated_coaster("error-log");
    assert_eq!(errors(&mut coaster), [""; 0]);

    coaster.send("fault rtc on");
    coaster.advance(120.0);
    coaster.send("fault rtc off");
    coaster.advance(60.0);
    coaster.send("fault scale on");
    coaster.advance(60.0);
    assert_eq!(
        errors(&mut coaster),
        [
            "number=2 to=now count=1 error=Scale not answering",
            "number=1 count=1 error=Clock not answering"
        ]
    );
    coaster.send("fault scale off");
    coaster.advance(2.0);
    let logged = coaster.send("errors");

    restart(&mut coaster);
    assert_eq!(coaster.send("errors"), logged);
    let mut menu = Menu::new();
    menu.open(&mut coaster, "Device & System", "Error Log");
    assert_eq!(coaster.state(), "ErrorLog");
    golden.add_pixels("scale", coaster.screen());
    coaster.turn(1);
    golden.add_pixels("clock", coaster.screen());
    coaster.click();
    assert_eq!(coaster.state(), "Settings");

    // "No" is highlighted first, and changes nothing
    menu.select(&mut coaster, "Clear Error Log");
    assert_eq!(coaster.state(), "ConfirmationScreen");
    coaster.click();
    assert_eq!(coaster.state(), "Settings");
    assert_eq!(coaster.send("errors"), logged);
    menu.select(&mut coaster, "Clear Error Log");
    coaster.turn(1);
    coaster.click();
    assert_eq!(coaster.state(), "Settings");
    assert_eq!(errors(&mut coaster), [""; 0]);
    menu.select(&mut coaster, "Error Log");
    golden.add_pixels("empty", coaster.screen());
    coaster.click();
    menu.leave(&mut coaster);

    restart(&mut coaster);
    assert_eq!(errors(&mut coaster), [""; 0]);
    golden.check();
}

#[test]
#[req("NVM-08")]
fn an_error_during_a_restart_has_no_known_end() {
    let mut coaster = calibrated_coaster("error-log-restart");
    coaster.send("fault scale on");
    coaster.advance(5.0);
    restart(&mut coaster);
    assert_eq!(
        errors(&mut coaster),
        ["number=1 to=unknown count=1 error=Scale not answering"]
    );
}

#[test]
#[req("NVM-08", "NVM-02")]
fn the_error_log_does_not_change_settings_or_history() {
    let mut coaster = calibrated_coaster("error-log-apart");
    coaster.send("setting set target-daily 2345");
    coaster.send("log fill 50");
    coaster.advance(2.0);
    let history = coaster.send("log dump 50");
    for _ in 0..3 {
        coaster.send("fault scale on");
        coaster.advance(3.0);
        coaster.send("fault scale off");
        coaster.advance(3700.0);
    }
    restart(&mut coaster);
    assert_eq!(coaster.send("errors").len(), 3);
    assert_eq!(coaster.get("setting get target-daily"), "2345");
    assert_eq!(coaster.get("setting get gradient"), "0.04");
    let dump = coaster.send("log dump 1000");
    let is_kept = dump.windows(history.len()).any(|part| part == history);
    assert!(history.len() == 50 && is_kept, "the history has changed");
}
