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

//! HT-08 and HT-14: every input counts, is shown in time, and turns the display on.

use crate::coaster::Coaster;
use crate::device::Screen;
use crate::limits::{blank_problem, input_times, list};
use crate::menu::open_system_menu;
use crate::reference::reference;
use crate::screen_text::read_row;
use crate::suite::{wait_until_scale_is_ready, wait_until_started};
use crate::weighing::{put, start_weighing};
use std::time::Duration;

/// The row of the screen in test mode that counts something
#[derive(Clone, Copy)]
enum Count {
    Clockwise,
    Anticlockwise,
    Presses,
}

fn read_count(pixels: &[u8], count: Count) -> Option<u32> {
    let (y, label) = match count {
        Count::Clockwise => (0, "CW Count = "),
        Count::Anticlockwise => (10, "CCW Count = "),
        Count::Presses => (20, "Press Count = "),
    };
    read_row(pixels, y, 21)?.strip_prefix(label)?.parse().ok()
}

/// What is on the screen now.
fn shown(coaster: &mut Coaster, count: Count) -> Result<u32, String> {
    let screen = coaster.screen()?;
    read_count(&screen.pixels, count).ok_or("the counts of test mode are not on the screen".into())
}

/// Sends the command this many times, no more often than every `period`, and gives how long each took to reach the
/// screen. Each must add one to the count.
fn timed(
    coaster: &mut Coaster,
    command: &str,
    count: Count,
    times: u32,
    period: Duration,
) -> Result<Vec<Duration>, String> {
    // To tell a late one from a lost one
    const LOST: Duration = Duration::from_secs(3);
    let before = shown(coaster, count)?;
    let mut measured = Vec::new();
    for number in 1..=times {
        let start = coaster.time();
        let time = coaster.time_to_screen(command, LOST, |screen| {
            read_count(&screen.pixels, count) == Some(before + number)
        })?;
        let now = shown(coaster, count)?;
        let time = time.ok_or(format!(
            "`{command}` number {number}: the count is {now}, not {}",
            before + number
        ))?;
        measured.push(time);
        coaster.pause_until(start + period)?;
    }
    Ok(measured)
}

/// HT-08
pub fn input(coaster: &mut Coaster) -> Result<(), String> {
    const LIMIT: Duration = Duration::from_millis(200);
    wait_until_started(coaster)?;
    wait_until_scale_is_ready(coaster)?;
    start_weighing(coaster)?;
    put(coaster, 400, "VesselPlaced")?;
    for turn in 1..=5 {
        let before = coaster.screen()?.pixels;
        let layout = coaster.value("status", "layout")?;
        let time = coaster.time_to_screen("enc 1", LIMIT, |screen| {
            screen.pixels[10 * 128..] != before[10 * 128..]
        })?;
        let now = coaster.value("status", "layout")?;
        if now == layout {
            return Err(format!("turn {turn}: the layout is still {layout}"));
        }
        if time.is_none() {
            coaster.problem(format!("turn {turn}: no other layout within 200 ms"));
        }
    }

    open_system_menu(coaster)?;
    coaster.step("enc 6", &reference!("menu", "device-test-mode"))?;
    coaster.send("btn click")?;
    coaster.pause(Duration::from_secs(1))?;

    let period = Duration::from_millis(100);
    let mut steps = timed(coaster, "enc 1 50", Count::Clockwise, 200, period)?;
    steps.extend(timed(
        coaster,
        "enc -1 50",
        Count::Anticlockwise,
        200,
        period,
    )?);
    let presses = timed(coaster, "btn click", Count::Presses, 100, 2 * period)?;
    for (what, times) in [("encoder steps", steps), ("presses", presses)] {
        let (problem, note) = input_times(what, &times, LIMIT);
        coaster.note(note);
        if let Some(problem) = problem {
            coaster.problem(problem);
        }
    }

    let mut counted = Vec::new();
    for (commands, count, times, what) in [
        (
            ["enc 100 50"; 2].as_slice(),
            Count::Clockwise,
            200,
            "steps clockwise",
        ),
        (
            &["enc -100 50"; 2],
            Count::Anticlockwise,
            200,
            "anticlockwise",
        ),
        (&["btn click"; 100], Count::Presses, 100, "presses"),
    ] {
        let before = shown(coaster, count)?;
        for command in commands {
            coaster.send(command)?;
        }
        coaster.pause(Duration::from_secs(1))?;
        let number = shown(coaster, count)? - before;
        if number != times {
            coaster.problem(format!("fast: {number} of {times} {what} counted"));
        }
        counted.push(format!("{number} of {times} {what}"));
    }
    let [clockwise, anticlockwise, presses] = counted.try_into().expect("three of them");
    coaster.note(format!(
        "fast: {clockwise}, {anticlockwise} and {presses} counted"
    ));
    Ok(())
}

/// A display that has timed out shows nothing.
fn is_lit(screen: &Screen) -> bool {
    screen.pixels.contains(&1)
}

/// HT-14
pub fn display_timeout(coaster: &mut Coaster) -> Result<(), String> {
    wait_until_started(coaster)?;
    wait_until_scale_is_ready(coaster)?;
    coaster.send("setting set display-timeout 5")?;
    start_weighing(coaster)?;
    put(coaster, 400, "VesselPlaced")?;
    // The timeout runs from here
    let mut last_input = coaster.time();
    coaster.send("enc 1")?;

    let (mut blank, mut woken) = (Vec::new(), Vec::new());
    for (input, command, substate, limit) in [
        ("press", "btn click", "VesselPlaced", 1),
        ("step", "enc 1", "VesselPlaced", 1),
        // The weight has to be steady first
        ("lift", "weight set 0", "VesselRemoved", 5),
    ] {
        let layout = coaster.value("status", "layout")?;
        coaster.pause_until(last_input + Duration::from_secs(290))?;
        while is_lit(&coaster.screen()?) {
            if coaster.time() > last_input + Duration::from_secs(310) {
                return Err("the display is still on 310 s after the last input".into());
            }
            coaster.pause(Duration::from_millis(100))?;
        }
        let time = coaster.time() - last_input;
        blank.push(format!("{:.1}", time.as_secs_f64()));
        if let Some(problem) = blank_problem(time) {
            coaster.problem(problem);
        }
        for _ in 0..50 {
            coaster.pause(Duration::from_millis(100))?;
            if is_lit(&coaster.screen()?) {
                return Err("the display turned on without an input".into());
            }
        }

        last_input = coaster.time();
        let limit = Duration::from_secs(limit);
        let time = coaster.time_to_screen(command, limit, is_lit)?;
        let time = time.ok_or(format!("a {input} did not turn the display on"))?;
        woken.push(time.as_millis());
        coaster.pause(Duration::from_secs(1))?;
        let status = coaster.send("status")?.join(" ");
        let wanted = format!("state=Monitoring substate={substate} layout={layout}");
        if !status.starts_with(&wanted) {
            return Err(format!("after a {input}: {status}, not {wanted}"));
        }
        coaster.save_screen(&format!("after-{input}"))?;
    }
    coaster.note(format!("blank {} s after the last input", list(blank)));
    coaster.note(format!(
        "on again {} ms after a press, {} ms after a step and {} ms after the vessel was lifted",
        woken[0], woken[1], woken[2]
    ));
    Ok(())
}
