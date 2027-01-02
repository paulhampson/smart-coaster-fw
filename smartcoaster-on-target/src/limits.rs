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

//! The limits that the tests of section 7 set for times, rates and memory.

use chrono::{NaiveDateTime, Timelike};
use std::fmt::Display;
use std::str::FromStr;
use std::time::Duration;

/// A value from a line of `name=value` pairs.
fn value<T: FromStr>(line: &str, name: &str) -> Result<T, String> {
    let mut pairs = line.split(' ').filter_map(|pair| pair.split_once('='));
    let pair = pairs.find(|(found, _)| *found == name);
    pair.and_then(|(_, value)| value.parse().ok())
        .ok_or(format!("no {name} in `{line}`"))
}

/// Rounded up, so that a time beyond a limit never looks as if it was within it.
fn whole_ms(time: Duration) -> u128 {
    time.as_micros().div_ceil(1000)
}

/// Gives a problem if any input took too long to reach the screen, and a line with what was measured.
pub fn input_times(what: &str, times: &[Duration], limit: Duration) -> (Option<String>, String) {
    let mut sorted = times.to_vec();
    sorted.sort();
    let count = sorted.len();
    let Some(longest) = sorted.last() else {
        return (Some(format!("no {what} were timed")), String::new());
    };
    let too_long = sorted.iter().filter(|time| **time > limit).count();
    let problem = (too_long > 0).then(|| {
        let limit = limit.as_millis();
        format!("{too_long} of {count} {what} took longer than {limit} ms to reach the screen")
    });
    let (longest, middle) = (whole_ms(*longest), whole_ms(sorted[count / 2]));
    let note = format!(
        "{count} {what}: on the screen within {longest} ms, half of them within {middle} ms"
    );
    (problem, note)
}

/// The reply to `led frames`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frames {
    pub number: u32,
    pub ms: u32,
    pub late: u32,
}

impl Frames {
    pub fn parse(line: &str) -> Result<Self, String> {
        Ok(Self {
            number: value(line, "number")?,
            ms: value(line, "ms")?,
            late: value(line, "late")?,
        })
    }
}

/// Gives a problem if the LEDs did not keep their rate, and a line with what was measured. `frames` were read about a second
/// apart.
pub fn led_rates(when: &str, frames: &[Frames]) -> (Option<String>, String) {
    const RATES: std::ops::RangeInclusive<u32> = 216..=264;
    let rate = |pair: &[Frames]| {
        let (updates, ms) = (pair[1].number - pair[0].number, pair[1].ms - pair[0].ms);
        // The time is that of the last update, so it stands still if there was none
        (f64::from(updates) * 1000.0 / f64::from(ms.max(1))).round() as u32
    };
    let rates: Vec<_> = frames.windows(2).map(rate).collect();
    let (Some(lowest), Some(highest)) = (rates.iter().min(), rates.iter().max()) else {
        return (
            Some(format!("{when}: the LEDs were not timed")),
            String::new(),
        );
    };
    let wrong = rates.iter().filter(|rate| !RATES.contains(rate)).count();
    let seconds = rates.len();
    let problem = (wrong > 0)
        .then(|| format!("{when}: {wrong} of {seconds} seconds did not have 216 to 264 updates"));
    let late = frames[frames.len() - 1].late - frames[0].late;
    let note = format!("{when}: {lowest} to {highest} updates per second, {late} of them late");
    (problem, note)
}

/// Gives the longest time since a task last ran, from the reply to `tasks`. Fails if one has not run for 5 s.
pub fn idle_times(lines: &[String]) -> Result<Duration, String> {
    const LIMIT_MS: u64 = 5000;
    const TASKS: [&str; 8] = [
        "input",
        "led",
        "weighing",
        "clock",
        "storage",
        "display",
        "application",
        "drink-monitor",
    ];
    let mut longest = 0;
    for task in TASKS {
        let start = format!("task={task} ");
        let line = lines.iter().find(|line| line.starts_with(&start));
        let line = line.ok_or(format!("there is no task {task}"))?;
        let idle = value(line, "idle-ms")?;
        if idle > LIMIT_MS {
            return Err(format!("the task {task} has not run for {idle} ms"));
        }
        longest = longest.max(idle);
    }
    Ok(Duration::from_millis(longest))
}

/// The reply to `mem`.
#[derive(Clone, Copy, Debug)]
pub struct Memory {
    pub heap: u32,
    /// The peak and the size, if the coaster can measure them
    pub stack: Option<(u32, u32)>,
}

impl Memory {
    pub fn parse(lines: &[String]) -> Result<Self, String> {
        let line = lines.join(" ");
        let stack = match line.contains("stack-") {
            true => Some((value(&line, "stack-peak")?, value(&line, "stack-size")?)),
            false => None,
        };
        Ok(Self {
            heap: value(&line, "heap-used")?,
            stack,
        })
    }
}

/// Gives the problems with the use of memory, and a line with what was measured. The heap in use goes up and down a
/// little, so the lowest value at the end counts, against the highest at the start.
pub fn memory_use(
    before: &[Memory],
    after: &[Memory],
    is_simulated: bool,
) -> (Vec<String>, String) {
    let mut problems = Vec::new();
    let heap_before = before.iter().map(|memory| memory.heap).max();
    let heap_after = after.iter().map(|memory| memory.heap).min();
    let (Some(heap_before), Some(heap_after)) = (heap_before, heap_after) else {
        return (vec!["the memory was not read".into()], String::new());
    };
    if heap_after > heap_before {
        problems.push(format!(
            "the heap in use rose from {heap_before} to {heap_after} bytes"
        ));
    }
    let mut note = format!("heap {heap_before} bytes before and {heap_after} after");
    match after[after.len() - 1].stack {
        Some((peak, size)) => {
            note += &format!(", stack peak {peak} of {size} bytes");
            if u64::from(peak) * 4 > u64::from(size) * 3 {
                problems.push(format!(
                    "the stack has used {peak} of {size} bytes, more than 75%"
                ));
            }
        }
        None if is_simulated => {}
        None => problems.push("the coaster does not give the use of its stack".into()),
    }
    (problems, note)
}

/// With a timeout of 5 minutes, the display must go off this long after the last input, give or take 5 s.
pub fn blank_problem(time: Duration) -> Option<String> {
    let is_right = (Duration::from_secs(295)..=Duration::from_secs(305)).contains(&time);
    let seconds = time.as_secs_f64();
    (!is_right).then(|| {
        format!("the display went off {seconds:.1} s after the last input, not 295 to 305 s")
    })
}

/// Whether the day's total may start again about now.
pub fn is_near_midnight(now: NaiveDateTime) -> bool {
    const TWO_MINUTES: u32 = 120;
    const DAY: u32 = 24 * 60 * 60;
    let seconds = now.num_seconds_from_midnight();
    !(TWO_MINUTES..DAY - TWO_MINUTES).contains(&seconds)
}

/// For a line with several measured times.
pub(crate) fn list(values: impl IntoIterator<Item = impl Display>) -> String {
    let values: Vec<_> = values.into_iter().map(|value| value.to_string()).collect();
    values.join(", ")
}
