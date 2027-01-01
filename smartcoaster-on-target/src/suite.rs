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
use crate::runner::{Outcome, Test, Tests};
use crate::weighing::{calibration, drink_cycle, real_scale};
use std::time::Duration;

mod release;

pub const TESTS: &[Test] = &[
    Test {
        id: "HT-01",
        name: "Start-up",
        requirements: &["SYS-01"],
        needs: Tests::TestImage,
        limit: Duration::from_secs(15),
        expected_errors: &[],
        run: start_up,
    },
    Test {
        id: "HT-02",
        name: "Real scale",
        requirements: &["WGH-01", "SYS-01"],
        needs: Tests::TestImage,
        limit: Duration::from_secs(180),
        expected_errors: &[],
        run: real_scale,
    },
    Test {
        id: "HT-03",
        name: "Calibration",
        requirements: &["WGH-02", "WGH-03", "WGH-04"],
        needs: Tests::TestImage,
        limit: Duration::from_secs(90),
        expected_errors: &[],
        run: calibration,
    },
    Test {
        id: "HT-04",
        name: "Drink cycle",
        requirements: &["MON-01", "MON-02", "MON-03", "MON-04", "SYS-09"],
        needs: Tests::TestImage,
        // Three minutes of it are for midnight
        limit: Duration::from_secs(260),
        expected_errors: &[],
        run: drink_cycle,
    },
    Test {
        id: "RT-01",
        name: "Identity",
        requirements: &["SET-12", "SYS-13"],
        needs: Tests::Release,
        limit: Duration::from_secs(30),
        expected_errors: &[],
        run: release::identity,
    },
    Test {
        id: "RT-02",
        name: "Start-up and use",
        requirements: &["SET-02"],
        needs: Tests::Release,
        limit: Duration::from_secs(330),
        expected_errors: &[],
        run: release::use_for_5_minutes,
    },
    Test {
        id: "RT-03",
        name: "Enter update mode",
        requirements: &["BOOT-01", "BOOT-02", "BOOT-09", "SYS-10"],
        needs: Tests::Release,
        limit: Duration::from_secs(60),
        expected_errors: &[],
        run: release::enter_update_mode,
    },
    Test {
        id: "RT-09",
        name: "USB identity",
        requirements: &["BOOT-03"],
        needs: Tests::Release,
        limit: Duration::from_secs(60),
        expected_errors: &[],
        run: release::usb_identity,
    },
];

/// The height of the bar with the date and time
const STATUS_BAR: usize = 10;

pub const WAITING: Reference = Reference {
    name: "wait",
    png: include_bytes!("../../smartcoaster-core/tests/golden/monitoring/waiting.png"),
    rows_left_out: STATUS_BAR,
};

/// Waits for the wait screen after a start or a restart.
pub(crate) fn wait_until_started(coaster: &mut Coaster) -> Result<(), String> {
    coaster.wait_for_screen(&WAITING, coaster.time() + Duration::from_secs(5))
}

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
        needs: Tests::TestImage,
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
        needs: Tests::TestImage,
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
