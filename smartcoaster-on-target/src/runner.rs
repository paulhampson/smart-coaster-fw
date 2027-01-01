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

//! Runs the tests one after the other, and goes on after a failure.

use crate::coaster::Coaster;
use crate::device::Device;
use crate::evidence::Evidence;
use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

/// The firmware that a test needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tests {
    /// The test image, which takes test commands
    TestImage,
    /// The files of a release
    Release,
}

#[derive(Clone)]
pub struct Test {
    /// As in section 7 of the verification plan
    pub id: &'static str,
    pub name: &'static str,
    pub requirements: &'static [&'static str],
    pub needs: Tests,
    pub limit: Duration,
    /// Parts of the error messages that the test causes on purpose. A panic is never expected
    pub expected_errors: &'static [&'static str],
    /// Starts just after the coaster was started
    pub run: fn(&mut Coaster) -> Result<(), String>,
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub id: &'static str,
    pub name: &'static str,
    pub time: Duration,
    /// Why it failed. Empty if it passed
    pub problems: Vec<String>,
    /// What it measured
    pub notes: Vec<String>,
}

impl Outcome {
    pub fn passed(&self) -> bool {
        self.problems.is_empty()
    }
}

/// Runs the tests, and tells `report` the result of each, line by line.
pub fn run(
    tests: &[Test],
    device: &mut dyn Device,
    evidence: &Evidence,
    report: &mut dyn FnMut(&str),
) -> Vec<Outcome> {
    let mut outcomes = Vec::new();
    for test in tests {
        let outcome = run_one(test, device, evidence).unwrap_or_else(|problem| Outcome {
            id: test.id,
            name: test.name,
            time: device.time(),
            problems: vec![problem],
            notes: Vec::new(),
        });
        let result = if outcome.passed() { "passed" } else { "FAILED" };
        let time = outcome.time.as_secs_f64();
        report(&format!(
            "{} {}: {result} in {time:.1} s",
            test.id, test.name
        ));
        for line in outcome.problems.iter().chain(&outcome.notes) {
            report(&format!("  {line}"));
        }
        outcomes.push(outcome);
    }
    outcomes
}

/// Fails if the test could not start.
fn run_one(test: &Test, device: &mut dyn Device, evidence: &Evidence) -> Result<Outcome, String> {
    let files = evidence.test(test.id)?;
    let started = device.start();
    started.map_err(|reason| format!("the coaster did not start: {reason}"))?;
    let mut coaster = Coaster::new(device, files, test);
    let result = catch_unwind(AssertUnwindSafe(|| (test.run)(&mut coaster)));
    let result = result.unwrap_or_else(|panic| {
        let message = message(panic.as_ref());
        Err(format!("the test panicked: {message}"))
    });
    Ok(coaster.finish(result))
}

/// What a panic says.
pub(crate) fn message(panic: &(dyn Any + Send)) -> &str {
    let text = panic.downcast_ref::<String>().map(String::as_str);
    text.or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("no message")
}
