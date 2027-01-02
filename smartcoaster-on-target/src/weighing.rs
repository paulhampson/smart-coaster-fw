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

//! The tests of the scale, its calibration and a drink cycle.

use crate::clock::clock;
use crate::coaster::Coaster;
use crate::menu::open_system_menu;
use crate::reference::reference;
use crate::scale::{GRAMS_PER_COUNT, Reading, check, middle};
use crate::suite::wait_until_started;
use chrono::TimeDelta;
use std::time::Duration;

/// HT-02
pub fn real_scale(coaster: &mut Coaster) -> Result<(), String> {
    wait_until_started(coaster)?;
    coaster.pause(Duration::from_secs(5))?;
    let empty = middle(&readings_after(coaster, 0)?).ok_or("the scale gives no readings")?;
    // With a calibration, the coaster would notice a reading that looks like a vessel
    use_calibration(coaster, empty, 7)?;
    coaster.pause(Duration::from_secs(5))?;

    for (name, is_saving) in [("at rest", false), ("while saving", true)] {
        let readings = a_minute_of_readings(coaster, is_saving)?;
        let (problems, note) = check(name, &readings);
        for problem in problems {
            coaster.problem(problem);
        }
        coaster.note(note);
        expect_substate(coaster, "WaitingForActivity", name)?;
    }
    Ok(())
}

/// The readings that the coaster still has with a number above this.
fn readings_after(coaster: &mut Coaster, number: u32) -> Result<Vec<Reading>, String> {
    let lines = coaster.send(&format!("weight readings {number}"))?;
    lines.iter().map(|line| Reading::parse(line)).collect()
}

fn a_minute_of_readings(coaster: &mut Coaster, is_saving: bool) -> Result<Vec<Reading>, String> {
    const MINUTE_MS: u32 = 60_000;
    let mut last = readings_after(coaster, 0)?.pop();
    let first = last.clone().ok_or("the scale gives no readings")?;
    let mut readings = vec![first.clone()];
    let mut saved = 0;
    while let Some(latest) = last.filter(|latest| latest.ms - first.ms < MINUTE_MS) {
        if is_saving {
            for _ in 0..4 {
                // Another value each time, or there would be nothing to save
                saved += 1;
                coaster.send(&format!("setting set target-daily {}", 2000 + saved % 100))?;
                coaster.pause(Duration::from_millis(10))?;
            }
        } else {
            coaster.pause(Duration::from_secs(1))?;
        }
        readings.extend(readings_after(coaster, latest.number)?);
        last = readings.last().cloned();
    }
    Ok(readings)
}

/// Stores a calibration for a scale that gives `empty` with nothing on it, and restarts the coaster so that it is used.
pub fn use_calibration(coaster: &mut Coaster, empty: i32, noise_bits: u32) -> Result<(), String> {
    // A coaster without a calibration measures the noise after it starts. It would store that over the test's value
    let end = coaster.time() + Duration::from_secs(10);
    while coaster.send("setting get noise-bits")? == ["unset"] {
        if coaster.time() > end {
            return Err("the coaster did not measure the noise of its scale".into());
        }
        coaster.pause(Duration::from_millis(100))?;
    }
    let step = f64::from(1 << noise_bits);
    for (name, value) in [
        ("tare", f64::from(empty) / step),
        // A load makes the readings of the test coaster smaller
        ("gradient", -GRAMS_PER_COUNT * step),
        ("noise-bits", noise_bits.into()),
    ] {
        coaster.send(&format!("setting set {name} {value}"))?;
    }
    coaster.restart()?;
    wait_until_started(coaster)
}

pub fn expect_substate(coaster: &mut Coaster, wanted: &str, when: &str) -> Result<(), String> {
    let substate = coaster.value("status", "substate")?;
    if substate != wanted {
        return Err(format!("{when}: the state is {substate} and not {wanted}"));
    }
    Ok(())
}

/// Like the empty scale of the test coaster.
pub const EMPTY: i32 = -384_800;
/// With 500 g on it.
pub(crate) const LOADED: i32 = EMPTY - 104_900;
/// In counts, up or down. Near to what the real scale has.
pub(crate) const NOISE: u32 = 60;

/// Stores a calibration like that of the test coaster, in which every 1/16 g is a whole number. Restarts the coaster, with
/// nothing on its scale.
pub fn use_exact_calibration(coaster: &mut Coaster) -> Result<(), String> {
    const NOISE_BITS: u32 = 4;
    let tare = EMPTY >> NOISE_BITS;
    for value in [
        format!("tare {tare}"),
        "gradient -0.0625".into(),
        format!("noise-bits {NOISE_BITS}"),
    ] {
        coaster.send(&format!("setting set {value}"))?;
    }
    coaster.restart()?;
    wait_until_started(coaster)?;
    put_on(coaster, 0.0)
}

/// Changes the weight on a calibrated coaster, and waits until it is steady.
pub fn put_on(coaster: &mut Coaster, grams: f64) -> Result<(), String> {
    coaster.send(&format!("weight set {grams}"))?;
    coaster.pause(Duration::from_secs(3))
}

/// Opens test mode from the menu, and gives the weight with 500 g on the scale.
fn weigh(coaster: &mut Coaster, steps: i32) -> Result<f64, String> {
    coaster.step(
        &format!("enc {steps}"),
        &reference!("menu", "device-test-mode"),
    )?;
    coaster.send("btn click")?;
    coaster.pause(Duration::from_secs(2))?;
    let mut furthest = 500.0_f64;
    for _ in 0..8 {
        coaster.pause(Duration::from_millis(500))?;
        let weight = coaster.value("status", "weight")?;
        let weight: f64 = weight
            .parse()
            .map_err(|_| format!("the weight is {weight}"))?;
        if (weight - 500.0).abs() > (furthest - 500.0).abs() {
            furthest = weight;
        }
    }
    if (furthest - 500.0).abs() > 1.0 {
        return Err(format!("500 g gives {furthest} g"));
    }
    Ok(furthest)
}

/// HT-03
pub fn calibration(coaster: &mut Coaster) -> Result<(), String> {
    wait_until_started(coaster)?;
    coaster.send(&format!("weight raw {EMPTY}"))?;
    coaster.send(&format!("weight noise {NOISE}"))?;
    open_system_menu(coaster)?;
    coaster.step("enc 4", &reference!("menu", "device-calibration"))?;
    coaster.step("btn click", &reference!("settings", "calibration-empty"))?;
    coaster.step("btn click", &reference!("settings", "calibration-wait"))?;
    // It takes 40 readings
    let end = coaster.time() + Duration::from_secs(15);
    coaster.wait_for_screen(&reference!("settings", "calibration-add-mass"), end)?;
    coaster.send(&format!("weight raw {LOADED}"))?;
    coaster.pause(Duration::from_secs(1))?;
    coaster.step("btn click", &reference!("settings", "calibration-complete"))?;
    let end = coaster.time() + Duration::from_secs(10);
    coaster.wait_for_screen(&reference!("menu", "device-calibration"), end)?;
    let before = weigh(coaster, 2)?;

    coaster.restart()?;
    wait_until_started(coaster)?;
    coaster.send(&format!("weight raw {LOADED}"))?;
    coaster.send(&format!("weight noise {NOISE}"))?;
    open_system_menu(coaster)?;
    let after = weigh(coaster, 6).map_err(|e| format!("after a restart: {e}"))?;
    coaster.note(format!(
        "500 g gives {before:.1} g, and {after:.1} g after a restart"
    ));
    Ok(())
}

/// The day's total starts again at midnight, so it must not come during the test.
fn let_midnight_pass(coaster: &mut Coaster) -> Result<(), String> {
    let now = clock(coaster)?;
    let in_two_minutes = now + TimeDelta::minutes(2);
    if in_two_minutes.date() != now.date() {
        // The total starts again within a minute after midnight
        coaster.pause(Duration::from_secs(185))?;
    }
    Ok(())
}

pub(crate) fn total(coaster: &mut Coaster) -> Result<f64, String> {
    let total = coaster.value("status", "total")?;
    total.parse().map_err(|_| format!("the total is {total}"))
}

/// Stores a calibration, and puts an empty scale in place of the real one.
pub(crate) fn start_weighing(coaster: &mut Coaster) -> Result<(), String> {
    // Fine steps, so that rounding hardly changes the amounts
    use_calibration(coaster, EMPTY, 5)?;
    coaster.send("weight set 0")?;
    coaster.send(&format!("weight noise {NOISE}"))?;
    coaster.pause(Duration::from_secs(5))
}

/// Gives the time for a changed weight to become steady, and expects this state.
pub(crate) fn put(coaster: &mut Coaster, grams: u32, substate: &str) -> Result<(), String> {
    put_on(coaster, grams.into())?;
    expect_substate(coaster, substate, &format!("{grams} g on the coaster"))
}

/// HT-04. A weight is given only once, because the coaster must not miss it.
pub fn drink_cycle(coaster: &mut Coaster) -> Result<(), String> {
    wait_until_started(coaster)?;
    let_midnight_pass(coaster)?;
    start_weighing(coaster)?;

    // The history of earlier tests is still there. This is before the first step, which must not count as a drink
    let start = total(coaster)?;
    let mut drunk = 0.0;
    for (what, grams, substate, rise) in [
        ("400 g placed", 400, "VesselPlaced", 0.0),
        ("lifted", 0, "VesselRemoved", 0.0),
        ("250 g placed", 250, "VesselPlaced", 150.0),
        ("lifted again", 0, "VesselRemoved", 150.0),
        ("refilled to 400 g", 400, "VesselPlaced", 150.0),
        ("9 g less, not lifted", 391, "VesselPlaced", 150.0),
    ] {
        coaster.send(&format!("weight set {grams}"))?;
        coaster.pause(Duration::from_secs(3))?;
        expect_substate(coaster, substate, what)?;
        drunk = total(coaster)? - start;
        if (drunk - rise).abs() > 0.5 {
            return Err(format!(
                "{what}: the total is {drunk:.1} ml higher, not {rise} ml"
            ));
        }
    }
    coaster.note(format!("total {drunk:.1} ml higher after drinking 150 ml"));
    Ok(())
}
