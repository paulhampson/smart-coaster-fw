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

#![allow(
    dead_code,
    reason = "each test program uses a different part of this module"
)]

#[path = "../../../smartcoaster-core/tests/common/golden.rs"]
pub mod golden;
#[path = "../../../smartcoaster-core/tests/common/png.rs"]
pub mod png;
#[path = "../../../smartcoaster-core/tests/common/screen_png.rs"]
pub mod screen_png;

use smartcoaster_sim::Coaster;
use std::path::Path;

/// Readings of the empty scale, and with 500 g on it, before noise.
pub const EMPTY: i32 = 84_000;
pub const LOADED: i32 = 284_000;

/// A new coaster, as it leaves the factory. Each test needs a name of its own.
#[track_caller]
pub fn new_coaster(test: &str) -> Coaster {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("coasters")
        .join(test);
    Coaster::start(env!("CARGO_BIN_EXE_smartcoaster-sim"), &folder)
}

/// A new coaster that has been calibrated, with an empty scale that is a little noisy.
#[track_caller]
pub fn calibrated_coaster(test: &str) -> Coaster {
    let mut coaster = new_coaster(test);
    coaster.send("setting set tare 5250");
    coaster.send("setting set gradient 0.04");
    coaster.send("setting set noise-bits 4");
    restart(&mut coaster);
    coaster
}

/// Restarts a calibrated coaster, with nothing on it.
#[track_caller]
pub fn restart(coaster: &mut Coaster) {
    coaster.restart();
    coaster.send("weight noise 40");
    load(coaster, 0.0);
}

/// Whether anything is on the screen. A display that has timed out shows nothing.
pub fn is_lit(coaster: &mut Coaster) -> bool {
    coaster.screen().contains(&1)
}

/// Turns the display on if it has timed out. This input does nothing else, so that the next one counts. It takes exactly a
/// second, or no time.
#[track_caller]
pub fn wake(coaster: &mut Coaster) {
    if !is_lit(coaster) {
        for command in ["btn press", "btn release"] {
            coaster.send(command);
            coaster.advance(0.5);
        }
        assert!(is_lit(coaster), "not turned on by the button");
    }
}

/// Changes the weight on a calibrated coaster, and waits until it is steady.
#[track_caller]
pub fn load(coaster: &mut Coaster, grams: f64) {
    coaster.send(&format!("weight set {grams}"));
    coaster.advance(3.0);
}

#[track_caller]
pub fn number(text: &str) -> f64 {
    let number = text.parse();
    number.unwrap_or_else(|_| panic!("{text:?} is not a number"))
}

#[track_caller]
pub fn assert_near(what: &str, actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{what} is {actual} and not {expected}, give or take {tolerance}"
    );
}

pub const MAIN: &[&str] = &["Drink Monitoring", "Device & System", "About", "Exit"];
const DRINK_MONITORING: &[&str] = &[
    "Target type",
    "Target",
    "Daily Target Time",
    "Clear logged data",
    "Back",
];
const DEVICE_AND_SYSTEM: &[&str] = &[
    HEADING,
    "LED Brightness",
    HEADING,
    "Brightness",
    "Display timeout",
    HEADING,
    "Set Date/Time",
    "Calibration",
    "Empty up to",
    "Test Mode",
    "Heap Status",
    "Error Log",
    "Clear Error Log",
    "Update Mode",
    "Back",
];
const HEADING: &str = "";

/// Where the highlight is in the settings menu.
pub struct Menu {
    items: &'static [&'static str],
    highlighted: usize,
}

impl Menu {
    pub fn new() -> Self {
        Self {
            items: MAIN,
            highlighted: 0,
        }
    }

    pub fn highlighted(&self) -> &'static str {
        self.items[self.highlighted]
    }

    pub fn is_main(&self) -> bool {
        self.items == MAIN
    }

    #[track_caller]
    pub fn turn(&mut self, coaster: &mut Coaster, steps: i32) {
        let count = self.items.len();
        let step = if steps > 0 { 1 } else { count - 1 };
        for _ in 0..steps.abs() {
            loop {
                self.highlighted = (self.highlighted + step) % count;
                if self.highlighted() != HEADING {
                    break;
                }
            }
        }
        coaster.turn(steps);
    }

    /// Presses the button on the highlighted item.
    #[track_caller]
    pub fn click(&mut self, coaster: &mut Coaster) {
        let (items, highlighted) = match self.highlighted() {
            "Drink Monitoring" => (DRINK_MONITORING, "Target type"),
            "Device & System" => (DEVICE_AND_SYSTEM, "LED Brightness"),
            "Back" if self.items == DRINK_MONITORING => (MAIN, "Drink Monitoring"),
            "Back" => (MAIN, "Device & System"),
            // The menu opens at its first item again
            "Exit" => (MAIN, "Drink Monitoring"),
            other => (self.items, other),
        };
        self.items = items;
        self.highlighted = items.iter().position(|item| *item == highlighted).unwrap();
        coaster.click();
    }

    /// Goes to an item of the open menu, and presses the button.
    #[track_caller]
    pub fn select(&mut self, coaster: &mut Coaster, item: &str) {
        assert!(self.items.contains(&item), "{item} is not in this menu");
        while self.highlighted() != item {
            self.turn(coaster, 1);
        }
        self.click(coaster);
    }

    /// From the monitoring screen, opens the settings and selects an item in one of the menus.
    #[track_caller]
    pub fn open(&mut self, coaster: &mut Coaster, menu: &str, item: &str) {
        assert_eq!(coaster.state(), "Monitoring");
        coaster.click();
        assert_eq!(coaster.state(), "Settings");
        self.select(coaster, menu);
        self.select(coaster, item);
    }

    /// From any menu, back to the monitoring screen.
    #[track_caller]
    pub fn leave(&mut self, coaster: &mut Coaster) {
        if !self.is_main() {
            self.select(coaster, "Back");
        }
        self.select(coaster, "Exit");
        assert_eq!(coaster.state(), "Monitoring");
    }
}
