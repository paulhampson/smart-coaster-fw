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
use crate::suite::WAITING;
use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

/// The firmware that a test needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tests {
    /// The test image, which takes test commands
    TestImage,
    /// The files of a release
    Release,
    /// The files of a release, and these. The test replaces the firmware, so the coaster is recovered after it
    Update(&'static [UpdateFile]),
}

/// A file for the tests of updates that is not part of the release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateFile {
    /// Those of the release before
    Previous,
    /// The command-line tool
    Loader,
    /// The application that never confirms that it started
    NeverConfirms,
}

impl UpdateFile {
    pub const ALL: [Self; 3] = [Self::Previous, Self::Loader, Self::NeverConfirms];

    /// The option that gives it.
    pub fn option(self) -> &'static str {
        match self {
            Self::Previous => "--previous",
            Self::Loader => "--loader",
            Self::NeverConfirms => "--never-confirms",
        }
    }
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
    let mut is_lost = false;
    for test in tests {
        let failed = |problem: &str, time| Outcome {
            id: test.id,
            name: test.name,
            time,
            problems: vec![problem.into()],
            notes: Vec::new(),
        };
        if is_lost {
            report(&format!("{} {}: {NOT_RUN}", test.id, test.name));
            outcomes.push(failed(NOT_RUN, Duration::ZERO));
            continue;
        }
        let outcome = run_one(test, device, evidence, test.id);
        let mut outcome = outcome.unwrap_or_else(|problem| failed(&problem, device.time()));
        if matches!(test.needs, Tests::Update(_)) {
            let started = Instant::now();
            match recover(test, device, evidence) {
                Ok(()) => {
                    let seconds = started.elapsed().as_secs();
                    let note = format!("the coaster was recovered in {seconds} s");
                    outcome.notes.push(note);
                }
                Err(reason) => {
                    is_lost = true;
                    let problem = format!("the coaster was not recovered: {reason}");
                    outcome.problems.push(problem);
                }
            }
        }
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

const NOT_RUN: &str = "not run, because the coaster was not recovered";

/// Puts the release back after a test that replaced the firmware, whatever state the coaster is in, and sees it start.
fn recover(test: &Test, device: &mut dyn Device, evidence: &Evidence) -> Result<(), String> {
    device.updates()?.recover()?;
    let starts = Test {
        limit: Duration::from_secs(10),
        expected_errors: &[],
        run: |coaster| coaster.see(&WAITING, Duration::from_secs(5)),
        ..test.clone()
    };
    let folder = format!("{}-recovery", test.id);
    let outcome = run_one(&starts, device, evidence, &folder)?;
    if outcome.passed() {
        Ok(())
    } else {
        Err(outcome.problems.join("; "))
    }
}

/// Fails if the test could not start.
fn run_one(
    test: &Test,
    device: &mut dyn Device,
    evidence: &Evidence,
    folder: &str,
) -> Result<Outcome, String> {
    let files = evidence.test(folder)?;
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
