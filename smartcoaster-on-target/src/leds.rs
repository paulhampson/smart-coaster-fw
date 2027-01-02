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

//! HT-15 and HT-16: what the LEDs show, and a scale that does not answer.

use crate::clock::{set_clock, with_own_clock};
use crate::coaster::Coaster;
use crate::led_patterns::{Colour, Pattern, Ring, parse_ring, turns};
use crate::limits::{Frames, led_rates};
use crate::menu::open_menu;
use crate::reference::{Reference, reference};
use crate::suite::{wait_until_scale_is_ready, wait_until_started};
use crate::weighing::{EMPTY, LOADED, NOISE, expect_substate, put, start_weighing, total};
use std::time::Duration;

const RED: Colour = [255, 0, 0];

/// What is sent to the LEDs over this time.
fn watch(coaster: &mut Coaster, time: Duration) -> Result<Vec<Ring>, String> {
    // A new screen can be there just before the LEDs are next updated
    coaster.pause(Duration::from_millis(50))?;
    let end = coaster.time() + time;
    let mut rings = Vec::new();
    while coaster.time() < end {
        rings.push(parse_ring(&coaster.send("led get")?.join(" "))?);
        coaster.pause(Duration::from_millis(20))?;
    }
    Ok(rings)
}

fn expect(coaster: &mut Coaster, when: &str, pattern: Pattern) -> Result<Vec<Ring>, String> {
    let rings = watch(coaster, Duration::from_secs(2))?;
    if let Err(problem) = pattern.check(&rings) {
        coaster.problem(format!("{when}: {problem}"));
    }
    Ok(rings)
}

/// Each colour of section 7 of the UI specification, just before and after the amount behind target at which it changes.
fn check_thresholds(coaster: &mut Coaster) -> Result<(), String> {
    const GREEN: Colour = [50, 168, 82];
    const AMBER: Colour = [245, 203, 66];
    const BEHIND: Colour = [227, 54, 54];
    let mut speeds = Vec::new();
    for (behind, colour) in [(50, GREEN), (51, AMBER), (200, AMBER), (201, BEHIND)] {
        // Nothing was drunk, so this is how far it is behind
        coaster.send(&format!("setting set target-hourly {behind}"))?;
        coaster.pause(Duration::from_secs(2))?;
        let when = format!("{behind} ml/hour behind");
        let start = coaster.time();
        let mut rings = expect(coaster, &when, Pattern::Rotating(colour))?;
        rings.extend(watch(coaster, Duration::from_secs(4))?);
        let time = (coaster.time() - start).as_secs_f64();
        speeds.push(turns(&rings, colour) as f64 / time);
    }
    let (amber, red) = (speeds[2], speeds[3]);
    if amber == 0.0 || red < 2.0 * amber {
        coaster.problem(format!(
            "red turns {:.1} times as fast as amber, not at least twice",
            red / amber
        ));
    }
    Ok(())
}

/// The patterns of the menu, calibration, test mode and About.
fn check_other_states(coaster: &mut Coaster) -> Result<(), String> {
    const PURPLE: Colour = [191, 64, 191];
    const VIOLET: Colour = [177, 3, 252];
    open_menu(coaster)?;
    coaster.step("enc 1", &reference!("menu", "settings-device-and-system"))?;
    coaster.step(
        "btn click",
        &reference!("menu", "device-led-brightness-max"),
    )?;
    expect(coaster, "menu", Pattern::Steady(PURPLE))?;

    coaster.send(&format!("weight raw {EMPTY}"))?;
    coaster.send(&format!("weight noise {NOISE}"))?;
    coaster.step("enc 4", &reference!("menu", "device-calibration"))?;
    coaster.step("btn click", &reference!("settings", "calibration-empty"))?;
    expect(coaster, "calibration, empty", Pattern::Steady(RED))?;
    coaster.step("btn click", &reference!("settings", "calibration-wait"))?;
    let end = coaster.time() + Duration::from_secs(15);
    coaster.wait_for_screen(&reference!("settings", "calibration-add-mass"), end)?;
    expect(
        coaster,
        "calibration, add the mass",
        Pattern::Pulsing(VIOLET),
    )?;
    coaster.send(&format!("weight raw {LOADED}"))?;
    coaster.pause(Duration::from_secs(1))?;
    coaster.step("btn click", &reference!("settings", "calibration-complete"))?;
    // This screen goes away by itself
    let rings = watch(coaster, Duration::from_secs(1))?;
    if let Err(problem) = Pattern::Rotating([0, 255, 0]).check(&rings) {
        coaster.problem(format!("calibration complete: {problem}"));
    }
    let end = coaster.time() + Duration::from_secs(10);
    coaster.wait_for_screen(&reference!("menu", "device-calibration"), end)?;

    coaster.step("enc 2", &reference!("menu", "device-test-mode"))?;
    coaster.send("btn click")?;
    coaster.pause(Duration::from_millis(500))?;
    expect(coaster, "test mode", Pattern::OneAtATime)?;
    coaster.send("btn hold 2100")?;
    coaster.see(
        &reference!("menu", "device-test-mode"),
        Duration::from_secs(5),
    )?;

    // About is in the menu before this one
    coaster.restart()?;
    wait_until_started(coaster)?;
    wait_until_scale_is_ready(coaster)?;
    open_menu(coaster)?;
    coaster.step("enc 2", &reference!("menu", "settings-about"))?;
    coaster.send("btn click")?;
    coaster.pause(Duration::from_millis(500))?;
    expect(coaster, "About", Pattern::Rainbow)?;
    coaster.send("btn click")?;
    coaster.see(
        &reference!("menu", "settings-about"),
        Duration::from_secs(5),
    )?;
    coaster.step("enc 1", &reference!("menu", "settings-exit"))?;
    coaster.send("btn click")?;
    coaster.pause(Duration::from_secs(1))
}

fn frames(coaster: &mut Coaster) -> Result<Frames, String> {
    Frames::parse(&coaster.send("led frames")?.join(" "))
}

/// Measures the rate for this many seconds, and sends the command again and again in the meantime.
fn check_rate(
    coaster: &mut Coaster,
    when: &str,
    seconds: u32,
    meanwhile: Option<&str>,
) -> Result<u32, String> {
    let mut readings = vec![frames(coaster)?];
    let mut sent = 0;
    for _ in 0..seconds {
        let end = coaster.time() + Duration::from_secs(1);
        while let Some(command) = meanwhile.filter(|_| coaster.time() < end) {
            coaster.send(command)?;
            sent += 1;
            // The simulated coaster takes no time for a command
            coaster.pause(Duration::from_millis(10))?;
        }
        coaster.pause_until(end)?;
        readings.push(frames(coaster)?);
    }
    let (problem, mut note) = led_rates(when, &readings);
    if let Some(problem) = problem {
        coaster.problem(problem);
    }
    if sent > 0 {
        note += &format!(", {sent} reads of the log");
    }
    coaster.note(note);
    Ok(sent)
}

/// HT-15
pub fn leds(coaster: &mut Coaster) -> Result<(), String> {
    const RECORDS: u32 = 200;
    /// More than an hour from the times that other tests set
    const NOTHING_DRUNK: &str = "2026-04-01T12:00:00";
    wait_until_started(coaster)?;
    with_own_clock(coaster, |coaster| {
        for setting in ["led-brightness 255", "target-type 1", "target-hourly 50"] {
            coaster.send(&format!("setting set {setting}"))?;
        }
        // Before the restart, so that drinks of other tests are not in the last hour
        set_clock(coaster, NOTHING_DRUNK)?;
        start_weighing(coaster)?;
        let drunk = coaster.value("status", "last-hour")?;
        if drunk != "0.0" {
            return Err(format!("{drunk} ml were drunk in the last hour, not 0"));
        }
        check_thresholds(coaster)
    })?;
    check_other_states(coaster)?;

    check_rate(coaster, "monitoring", 20, None)?;
    // Each change of the target adds a record
    for number in 0..RECORDS {
        coaster.send(&format!("setting set target-hourly {}", 50 + number % 2))?;
        coaster.pause(Duration::from_millis(50))?;
    }
    coaster.pause(Duration::from_secs(2))?;
    let records = coaster.send("log read")?.join(" ");
    if records.parse().is_ok_and(|records: u32| records < RECORDS) {
        return Err(format!("the history has only {records} records"));
    }
    check_rate(coaster, "reading the log", 60, Some("log read"))?;
    Ok(())
}

/// Whether anything is between the date and the time in the status bar.
fn is_warning_shown(coaster: &mut Coaster) -> Result<bool, String> {
    let screen = coaster.screen()?;
    let mut bar = screen.pixels.chunks(128).take(10);
    Ok(bar.any(|row| row[62..96].contains(&1)))
}

fn expect_warning(coaster: &mut Coaster, when: &str, wanted: bool) -> Result<(), String> {
    if is_warning_shown(coaster)? != wanted {
        let is = if wanted { "not shown" } else { "still shown" };
        coaster.save_screen("warning")?;
        return Err(format!("{when}: the warning icon is {is}"));
    }
    Ok(())
}

/// HT-16
pub fn scale_fault(coaster: &mut Coaster) -> Result<(), String> {
    const SCALE_ERROR: Reference =
        reference!("monitoring", "scale-error", Reference::BELOW_STATUS_BAR);
    wait_until_started(coaster)?;
    wait_until_scale_is_ready(coaster)?;
    coaster.send("setting set led-brightness 255")?;
    start_weighing(coaster)?;
    put(coaster, 400, "VesselPlaced")?;
    expect_warning(coaster, "before the fault", false)?;

    coaster.send("fault scale on")?;
    coaster.see(&SCALE_ERROR, Duration::from_secs(5))?;
    expect(coaster, "scale error", Pattern::Pulsing(RED))?;
    let errors = coaster.send("errors")?.join("; ");
    if !errors.contains("Scale not answering") {
        coaster.problem(format!("the scale is not in the error log: {errors}"));
    }
    coaster.step(
        "btn click",
        &reference!("menu", "settings-drink-monitoring"),
    )?;
    coaster.step("enc 1", &reference!("menu", "settings-device-and-system"))?;
    coaster.step("enc 2", &reference!("menu", "settings-exit"))?;
    coaster.send("btn click")?;
    coaster.see(&SCALE_ERROR, Duration::from_secs(5))?;

    // The message goes only once a vessel has moved (WGH-06). So it comes back lighter, and that drink must count too
    let before = total(coaster)?;
    put(coaster, 250, "Error")?;
    coaster.send("fault scale off")?;
    coaster.pause(Duration::from_secs(5))?;
    expect_substate(coaster, "VesselPlaced", "after the fault")?;
    let drunk = total(coaster)? - before;
    if (drunk - 150.0).abs() > 1.0 {
        coaster.problem(format!(
            "after the fault: the total is {drunk:.1} ml higher, not 150 ml"
        ));
    }
    expect_warning(coaster, "after the fault", true)?;
    put(coaster, 0, "VesselRemoved")?;
    expect_warning(coaster, "after the vessel was lifted", true)?;
    put(coaster, 400, "VesselPlaced")?;
    expect_warning(coaster, "after the vessel was placed again", false)
}
