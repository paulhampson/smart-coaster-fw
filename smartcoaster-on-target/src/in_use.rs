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

//! HT-13 and HT-18: long use.

use crate::clock::clock;
use crate::coaster::Coaster;
use crate::limits::{Memory, idle_times, is_near_midnight, memory_use};
use crate::reference::Reference;
use crate::reference::reference;
use crate::suite::{wait_until_scale_is_ready, wait_until_started};
use crate::weighing::{expect_substate, put, start_weighing, total};
use std::time::Duration;

/// What the vessel holds when it is full, in grams
const FULL: u32 = 400;
/// The size of each drink, in ml
const DRINK: u32 = 135;

/// Counts drinks, and checks the total after each.
#[derive(Default)]
struct Drinks {
    number: u32,
    compared: u32,
}

impl Drinks {
    /// Call this after the vessel came back with a drink less in it. `before` is the total from before that.
    fn check(&mut self, coaster: &mut Coaster, before: f64) -> Result<(), String> {
        self.number += 1;
        let after = total(coaster)?;
        // The total may have started again
        if is_near_midnight(clock(coaster)?) {
            return Ok(());
        }
        self.compared += 1;
        let rise = after - before;
        if (rise - f64::from(DRINK)).abs() > 1.0 {
            return Err(format!(
                "drink {}: the total rose by {rise:.1} ml, not {DRINK} ml",
                self.number
            ));
        }
        Ok(())
    }
}

/// HT-13
pub fn monitoring_in_menu(coaster: &mut Coaster) -> Result<(), String> {
    const ITEMS: [Reference; 4] = [
        reference!("menu", "settings-drink-monitoring"),
        reference!("menu", "settings-device-and-system"),
        reference!("menu", "settings-about"),
        reference!("menu", "settings-exit"),
    ];
    const TIME: Duration = Duration::from_secs(600);
    wait_until_started(coaster)?;
    wait_until_scale_is_ready(coaster)?;
    start_weighing(coaster)?;
    put(coaster, FULL, "VesselPlaced")?;
    coaster.step(
        "btn click",
        &reference!("menu", "settings-drink-monitoring"),
    )?;
    let start = coaster.time();
    let mut drinks = Drinks::default();
    // Forwards to the end of the menu, and back
    let mut moves = [
        ("enc 1", 1),
        ("enc 1", 2),
        ("enc 1", 3),
        ("enc -1", 2),
        ("enc -1", 1),
        ("enc -1", 0),
    ]
    .into_iter()
    .cycle();
    while coaster.time() < start + TIME {
        let before = total(coaster)?;
        for grams in [0, FULL - DRINK] {
            coaster.send(&format!("weight set {grams}"))?;
            coaster.pause(Duration::from_secs(3))?;
        }
        drinks.check(coaster, before)?;
        let (command, item) = moves.next().expect("it goes on for ever");
        coaster.step(command, &ITEMS[item])?;
        for grams in [0, FULL] {
            coaster.send(&format!("weight set {grams}"))?;
            coaster.pause(Duration::from_secs(3))?;
        }
    }
    let (number, compared) = (drinks.number, drinks.compared);
    let ml = number * DRINK;
    coaster.note(format!(
        "{number} drinks, {ml} ml in all, each counted to within 1 ml"
    ));
    if compared < number {
        let left_out = number - compared;
        coaster.note(format!(
            "{left_out} drinks around midnight were not compared"
        ));
    }
    Ok(())
}

/// The use of memory over about 10 s, in the same place as before.
fn twenty_readings(coaster: &mut Coaster) -> Result<Vec<Memory>, String> {
    let mut readings = Vec::new();
    for _ in 0..20 {
        readings.push(Memory::parse(&coaster.send("mem")?)?);
        coaster.pause(Duration::from_millis(500))?;
    }
    Ok(readings)
}

/// The longest times that were measured.
#[derive(Default)]
struct Longest {
    input: Duration,
    idle: Duration,
}

/// Opens the menu, goes to its end and leaves it. Then shows the next layout.
fn use_menu_and_layout(coaster: &mut Coaster, longest: &mut Longest) -> Result<(), String> {
    const LIMIT: Duration = Duration::from_millis(500);
    let menu = [
        ("btn click", reference!("menu", "settings-drink-monitoring")),
        ("enc 1 50", reference!("menu", "settings-device-and-system")),
        ("enc 1 50", reference!("menu", "settings-about")),
        ("enc 1 50", reference!("menu", "settings-exit")),
    ];
    for (command, wanted) in menu {
        let pixels = wanted.screen();
        let time = coaster.time_to_screen(command, LIMIT, |screen| screen.pixels == pixels)?;
        let time = time.ok_or(format!("no {} within 500 ms of `{command}`", wanted.name))?;
        longest.input = longest.input.max(time);
    }
    for command in ["btn click", "enc 1 50"] {
        let before = coaster.screen()?.pixels;
        // The time in the status bar changes by itself
        let time = coaster.time_to_screen(command, LIMIT, |screen| {
            screen.pixels[10 * 128..] != before[10 * 128..]
        })?;
        let time = time.ok_or(format!("nothing new within 500 ms of `{command}`"))?;
        longest.input = longest.input.max(time);
    }
    let state = coaster.value("status", "state")?;
    if state != "Monitoring" {
        return Err(format!("the menu was left, but the state is {state}"));
    }
    Ok(())
}

/// HT-18
pub fn load(coaster: &mut Coaster) -> Result<(), String> {
    const TIME: Duration = Duration::from_secs(900);
    const CYCLE: Duration = Duration::from_secs(5);
    const MINUTE: Duration = Duration::from_secs(60);
    wait_until_started(coaster)?;
    wait_until_scale_is_ready(coaster)?;
    let is_simulated = coaster.send("version")?.join(" ").contains("simulated");
    start_weighing(coaster)?;
    put(coaster, FULL, "VesselPlaced")?;
    coaster.send("weight set 0")?;
    coaster.pause(Duration::from_secs(3))?;
    let before = twenty_readings(coaster)?;
    let first_layout = coaster.value("status", "layout")?;

    let start = coaster.time();
    let (mut drinks, mut longest) = (Drinks::default(), Longest::default());
    let (mut cycles, mut next_memory) = (0, start + MINUTE);
    // The vessel was lifted full. It comes back with a drink less, is lifted, and comes back full
    let mut is_full = true;
    while coaster.time() < start + TIME {
        let cycle = coaster.time();
        let total_before = total(coaster)?;
        let is_lifted = cycles % 2 == 1;
        let (grams, substate) = match (is_lifted, is_full) {
            (true, _) => (0, "VesselRemoved"),
            (false, true) => (FULL - DRINK, "VesselPlaced"),
            (false, false) => (FULL, "VesselPlaced"),
        };
        coaster.send(&format!("weight set {grams}"))?;
        // Another value each time, or there would be nothing to save
        let target = 2000 + cycles % 100;
        coaster.send(&format!("setting set target-daily {target}"))?;
        coaster.pause(Duration::from_secs(3))?;
        expect_substate(coaster, substate, &format!("cycle {cycles}"))?;
        if !is_lifted {
            if is_full {
                drinks.check(coaster, total_before)?;
            }
            is_full = !is_full;
        }
        use_menu_and_layout(coaster, &mut longest)?;
        longest.idle = longest.idle.max(idle_times(&coaster.send("tasks")?)?);
        if coaster.time() > next_memory {
            coaster.send("mem")?;
            next_memory += MINUTE;
        }
        cycles += 1;
        coaster.pause_until(cycle + CYCLE)?;
    }

    // Back to the screen of the first readings
    coaster.send("weight set 0")?;
    for _ in 0..6 {
        if coaster.value("status", "layout")? == first_layout {
            break;
        }
        coaster.send("enc 1")?;
    }
    coaster.pause(Duration::from_secs(3))?;
    let after = twenty_readings(coaster)?;
    let (problems, memory) = memory_use(&before, &after, is_simulated);
    for problem in problems {
        coaster.problem(problem);
    }
    let (input, idle) = (longest.input.as_millis(), longest.idle.as_millis());
    coaster.note(format!(
        "{cycles} cycles, {} drinks: input on the screen within {input} ms, longest idle time of a task {idle} ms",
        drinks.number
    ));
    if drinks.compared < drinks.number {
        let left_out = drinks.number - drinks.compared;
        coaster.note(format!(
            "{left_out} drinks around midnight were not compared"
        ));
    }
    coaster.note(memory);
    Ok(())
}
