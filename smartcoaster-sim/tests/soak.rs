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

//! SIM-SOAK: weeks of random use. The starting numbers are fixed, so each run is the same.
//!
//! Four coasters share the time, so that they can run side by side.

mod common;

use common::{EMPTY, LOADED, Menu, calibrated_coaster, load, number, wake};
use smartcoaster_sim::Coaster;
use smartcoaster_test_macros::req;
use std::collections::BTreeSet;

const DAYS: f64 = 8.0;
/// The monitoring screens that the encoder goes round.
const LAYOUTS: i32 = 5;
const DAY: f64 = 24.0 * 3600.0;

/// A xorshift generator.
struct Random(u64);

impl Random {
    /// From 0 to one less than this.
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % limit
    }

    /// From one step per second to the fastest that `enc` allows.
    fn speed(&mut self) -> u32 {
        self.below(50) as u32 + 1
    }

    /// Up to 4 steps either way.
    fn steps(&mut self) -> i32 {
        self.below(9) as i32 - 4
    }
}

struct Soak {
    coaster: Coaster,
    random: Random,
    menu: Menu,
    seconds: f64,
    /// The latest inputs, for when the test fails.
    inputs: Vec<String>,
    states: BTreeSet<String>,
}

impl Soak {
    fn new(number: u64) -> Self {
        let mut coaster = calibrated_coaster(&format!("soak-{number}"));
        // `notices_a_vessel` starts by taking one away
        load(&mut coaster, 540.0);
        Self {
            coaster,
            random: Random(number * 7919 + 1),
            menu: Menu::new(),
            seconds: 0.0,
            inputs: Vec::new(),
            states: BTreeSet::new(),
        }
    }

    fn advance(&mut self, seconds: f64) {
        self.coaster.advance(seconds);
        self.seconds += seconds;
    }

    fn weigh(&mut self, grams: u64) {
        self.inputs.push(format!("{grams} g"));
        self.coaster.send(&format!("weight set {grams}"));
        self.advance(5.0);
    }

    fn drink_or_refill(&mut self) {
        let before = 100 + self.random.below(500);
        self.weigh(before);
        self.weigh(0);
        let after = before - 50 + self.random.below(100);
        self.weigh(after);
    }

    fn turn_on_monitoring_screen(&mut self) {
        // Enough to go round more than once
        let steps = self.random.below(19) as i32 - 9;
        let speed = self.random.speed();
        self.inputs.push(format!("turn {steps} at {speed}/s"));
        self.coaster.turn_speed = speed;
        let layout = |coaster: &mut Coaster| number(&coaster.value("status", "layout")) as i32;
        let before = layout(&mut self.coaster);
        self.coaster.turn(steps);
        self.advance(1.0);
        let expected = (before - 1 + steps).rem_euclid(LAYOUTS) + 1;
        let now = layout(&mut self.coaster);
        assert_eq!(now, expected, "the layout after {:?}", self.inputs);
    }

    /// Calibrates with the right mass, because a wrong one would make all later weights wrong.
    fn calibrate(&mut self) {
        assert_eq!(self.coaster.state(), "Calibration");
        for counts in [EMPTY, LOADED] {
            self.coaster.send(&format!("weight raw {counts}"));
            self.advance(3.0);
            self.coaster.click();
            self.advance(5.0);
        }
        assert_eq!(self.coaster.state(), "Settings", "after {:?}", self.inputs);
    }

    /// Turns and presses at random in the settings, then goes back to monitoring.
    fn visit_settings(&mut self) {
        self.inputs.push("open settings".into());
        self.coaster.click();
        // Without this, a coaster that ignores all input would seem to be back from the settings at once
        let state = self.coaster.state();
        assert_eq!(state, "Settings", "after {:?}", self.inputs);
        // The menu always opens at its first item, so half of the visits start further in
        if self.random.below(2) == 0 {
            let page = ["Drink Monitoring", "Device & System"][self.random.below(2) as usize];
            self.inputs.push(format!("open {page}"));
            self.menu.select(&mut self.coaster, page);
        }
        for _ in 0..self.random.below(20) {
            match self.random.below(20) {
                // Monitoring carries on with the settings open
                0 => self.drink_or_refill(),
                1 => {
                    let wait = self.random.below(1800);
                    self.inputs.push(format!("wait {wait} s"));
                    self.advance(wait as f64);
                    wake(&mut self.coaster);
                }
                _ => {}
            }
            let state = self.coaster.state();
            let in_menu = state == "Settings";
            let steps = self.random.steps();
            self.coaster.turn_speed = self.random.speed();
            let press = self.random.below(3) == 0;
            let calibrates = press && in_menu && self.menu.highlighted() == "Calibration";
            let asks_to_restart = press && in_menu && self.menu.highlighted() == "Update Mode";
            let input = if press {
                "press"
            } else {
                &format!("turn {steps}")
            };
            self.inputs.push(format!("{input} in {state}"));
            match (in_menu, press) {
                (true, true) => self.menu.click(&mut self.coaster),
                (true, false) => self.menu.turn(&mut self.coaster, steps),
                (false, true) => self.coaster.click(),
                (false, false) => self.coaster.turn(steps),
            }
            self.states.insert(state);
            self.advance(0.3);
            if calibrates {
                self.states.insert(self.coaster.state());
                self.calibrate();
            }
            if asks_to_restart {
                // Always "No", because this test is about a coaster that stays on. `update_mode.rs` tests the restart
                self.states.insert(self.coaster.state());
                self.coaster.click();
                assert_eq!(self.coaster.state(), "Settings", "after {:?}", self.inputs);
            }
        }
        self.go_back();
    }

    /// Finds the way back to monitoring, as a user would.
    fn go_back(&mut self) {
        for _ in 0..200 {
            let state = self.coaster.state();
            match state.as_str() {
                "Monitoring" => return,
                "Settings" => self.menu.leave(&mut self.coaster),
                "TestScreen" => {
                    self.coaster.send("btn hold 2100");
                }
                _ => {
                    // Presses each choice in turn, until one closes the screen
                    self.coaster.click();
                    if self.coaster.state() == state {
                        self.coaster.turn(1);
                    }
                }
            }
            self.advance(0.3);
        }
        panic!("no way back from {}", self.coaster.state());
    }

    /// Whether the coaster notices that its vessel is taken away, and then that one is put back. `status` gives the last
    /// that the application said, so a coaster that has stopped would still say that a vessel is there. It may take a
    /// second try, because the drink monitor may still be busy with the event before.
    fn notices_a_vessel(&mut self) -> bool {
        (0..2).any(|_| {
            self.coaster.send(&format!("weight raw {EMPTY}"));
            self.advance(5.0);
            let removed = self.coaster.value("status", "substate") == "VesselRemoved";
            self.weigh(540);
            removed && self.coaster.value("status", "substate") == "VesselPlaced"
        })
    }

    fn run(mut self) -> BTreeSet<String> {
        // The menu takes a little memory the first time that a submenu opens, and keeps it
        self.menu
            .open(&mut self.coaster, "Drink Monitoring", "Back");
        self.menu.leave(&mut self.coaster);
        let heap_used = self.coaster.value("mem", "heap-used");
        while self.seconds < DAYS * DAY {
            match self.random.below(10) {
                0..=4 => self.drink_or_refill(),
                5..=6 => self.turn_on_monitoring_screen(),
                _ => self.visit_settings(),
            }
            // Short enough for about 30 visits to the settings a day, so that the rarer screens are opened too
            let wait = self.random.below(1800);
            self.advance(wait as f64);

            let recent = self.inputs.len().saturating_sub(40);
            self.inputs.drain(..recent);
            let state = self.coaster.state();
            assert!(
                state == "Monitoring" && self.notices_a_vessel(),
                "stopped in {state} after {:.2} days, after {:?}: {:?}",
                self.seconds / DAY,
                self.inputs,
                self.coaster.send("tasks")
            );
        }
        let now_used = self.coaster.value("mem", "heap-used");
        assert_eq!(now_used, heap_used, "bytes of heap in use");
        self.states
    }
}

/// Runs one of the coasters. Between its visits to the settings it must have opened most of the screens there, or the
/// test does not show much.
fn soak(number: u64) {
    let states = Soak::new(number).run();
    assert!(states.len() >= 8, "it only opened {states:?}");
}

#[test]
#[req("DSP-02")]
fn soak_1() {
    soak(1);
}

#[test]
#[req("DSP-02")]
fn soak_2() {
    soak(2);
}

#[test]
#[req("DSP-02")]
fn soak_3() {
    soak(3);
}

#[test]
#[req("DSP-02")]
fn soak_4() {
    soak(4);
}
