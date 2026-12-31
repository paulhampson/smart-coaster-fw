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

//! The tests, in the order in which they run. Section 7 of the verification plan describes them.

use crate::coaster::{Coaster, Reference};
use crate::runner::{Outcome, Test};
use std::time::Duration;

pub const TESTS: &[Test] = &[Test {
    id: "HT-01",
    name: "Start-up",
    requirements: &["SYS-01"],
    limit: Duration::from_secs(15),
    expected_errors: &[],
    run: start_up,
}];

/// The height of the bar with the date and time
const STATUS_BAR: usize = 10;

pub const WAITING: Reference = Reference {
    name: "wait",
    png: include_bytes!("../../smartcoaster-core/tests/golden/monitoring/waiting.png"),
    rows_left_out: STATUS_BAR,
};

fn start_up(coaster: &mut Coaster) -> Result<(), String> {
    const LIMIT: Duration = Duration::from_secs(5);
    coaster.wait_for_screen(&WAITING, LIMIT)?;
    let status = coaster.send("status")?.join(" ");
    for wanted in ["state=Monitoring", "substate=WaitingForActivity"] {
        if !status.split(' ').any(|value| value == wanted) {
            return Err(format!("no {wanted} in the status: {status}"));
        }
    }
    // Some of the start-up comes after the first screen
    coaster.pause_until(LIMIT)
}

/// These must fail. They show, on a real coaster, that the program notices when the firmware goes wrong.
pub const SELF_CHECK: [Test; 2] = [
    Test {
        id: "CHECK-ERROR",
        name: "Error message",
        requirements: &[],
        limit: Duration::from_secs(15),
        expected_errors: &[],
        run: |coaster| {
            coaster.wait_for_screen(&WAITING, Duration::from_secs(5))?;
            coaster.send("fault scale on")?;
            coaster.pause(Duration::from_secs(3))
        },
    },
    Test {
        id: "CHECK-PANIC",
        name: "Panic",
        requirements: &[],
        limit: Duration::from_secs(15),
        expected_errors: &[],
        run: |coaster| {
            coaster.wait_for_screen(&WAITING, Duration::from_secs(5))?;
            // It cannot reply
            let _ = coaster.send("panic");
            coaster.pause(Duration::from_secs(1))
        },
    },
];

/// Whether each of them failed for the right reason, and for no other.
pub fn self_check_results(outcomes: &[Outcome]) -> [(&'static str, bool); 2] {
    let reasons = ["error in the log: ", "panicked at"];
    let messages = ["Scale reading failed", "asked for by a test command"];
    std::array::from_fn(|i| {
        let test = &SELF_CHECK[i];
        let is_right = outcomes
            .iter()
            .find(|outcome| outcome.id == test.id)
            .and_then(|outcome| outcome.problems.first())
            .is_some_and(|problem| problem.contains(reasons[i]) && problem.contains(messages[i]));
        (test.name, is_right)
    })
}
