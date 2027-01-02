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

use crate::clock::date_and_time;
use crate::coaster::Coaster;
use crate::diagnostics::diagnostic_screens;
use crate::history::{history, midnight, rates};
use crate::layouts::monitoring_layouts;
use crate::menu::every_item;
use crate::reference::Reference;
use crate::runner::{Outcome, Test, Tests, UpdateFile};
use crate::settings::every_setting;
use crate::weighing::{calibration, drink_cycle, real_scale};
use std::time::Duration;

mod release;
mod update;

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
        id: "HT-05",
        name: "Rates and targets",
        requirements: &[
            "MON-06", "MON-07", "MON-08", "TGT-01", "TGT-04", "TGT-05", "TGT-06",
        ],
        needs: Tests::TestImage,
        limit: Duration::from_secs(200),
        expected_errors: &[],
        run: rates,
    },
    Test {
        id: "HT-06",
        name: "Midnight",
        requirements: &["MON-05"],
        needs: Tests::TestImage,
        limit: Duration::from_secs(180),
        expected_errors: &[],
        run: midnight,
    },
    Test {
        id: "HT-07",
        name: "Monitoring layouts",
        requirements: &[
            "DSP-01", "DSP-02", "DSP-03", "DSP-04", "DSP-05", "DSP-06", "DSP-07", "DSP-08",
            "DSP-09",
        ],
        needs: Tests::TestImage,
        limit: Duration::from_secs(180),
        expected_errors: &[],
        run: monitoring_layouts,
    },
    Test {
        id: "HT-09",
        name: "Menu",
        requirements: &["SET-02", "SET-03", "SET-04", "SET-05"],
        needs: Tests::TestImage,
        limit: Duration::from_secs(90),
        expected_errors: &[],
        run: every_item,
    },
    Test {
        id: "HT-10",
        name: "Settings",
        requirements: &[
            "TGT-02", "TGT-03", "SET-06", "SET-07", "SET-08", "SET-09", "SET-15", "NVM-01",
        ],
        needs: Tests::TestImage,
        // Five minutes of it are for the display timeout
        limit: Duration::from_secs(600),
        // The empty limit matters only after a scale fault, which the test causes
        expected_errors: &["Scale reading failed"],
        run: every_setting,
    },
    Test {
        id: "HT-11",
        name: "Date and time",
        requirements: &["SET-09", "TIM-01", "TIM-02", "SYS-01"],
        needs: Tests::TestImage,
        limit: Duration::from_secs(120),
        expected_errors: &[],
        run: date_and_time,
    },
    Test {
        id: "HT-12",
        name: "History",
        requirements: &["NVM-03", "NVM-04", "SET-10"],
        needs: Tests::TestImage,
        limit: Duration::from_secs(1000),
        expected_errors: &[],
        run: history,
    },
    Test {
        id: "HT-17",
        name: "Test mode, About and heap screens",
        requirements: &["SET-12", "SYS-02", "SYS-03"],
        needs: Tests::TestImage,
        limit: Duration::from_secs(120),
        expected_errors: &[],
        run: diagnostic_screens,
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
        id: "RT-04",
        name: "Update over USB",
        requirements: &[
            "BOOT-03", "BOOT-04", "BOOT-07", "BOOT-09", "BOOT-13", "HOST-01", "HOST-02", "NVM-02",
        ],
        needs: Tests::Update(&[UpdateFile::Previous, UpdateFile::Loader]),
        limit: Duration::from_secs(400),
        expected_errors: &[],
        run: update::from_previous_release,
    },
    Test {
        id: "RT-05",
        name: "Damaged or too large image",
        requirements: &["BOOT-05", "BOOT-10", "HOST-04"],
        needs: Tests::Update(&[UpdateFile::Loader, UpdateFile::NeverConfirms]),
        limit: Duration::from_secs(150),
        expected_errors: &["Image is too large", "Image hash does not match"],
        run: update::refused_images,
    },
    Test {
        id: "RT-06",
        name: "Interrupted transfer",
        requirements: &["BOOT-12"],
        needs: Tests::Update(&[UpdateFile::Loader]),
        limit: Duration::from_secs(450),
        expected_errors: &[],
        run: update::interrupted_transfer,
    },
    Test {
        id: "RT-07",
        name: "Interrupted installation",
        requirements: &["BOOT-11"],
        needs: Tests::Update(&[UpdateFile::Previous, UpdateFile::Loader]),
        limit: Duration::from_secs(300),
        expected_errors: &[],
        run: update::interrupted_installation,
    },
    Test {
        id: "RT-08",
        name: "Rollback",
        requirements: &["BOOT-06"],
        needs: Tests::Update(&[UpdateFile::Loader, UpdateFile::NeverConfirms]),
        limit: Duration::from_secs(300),
        expected_errors: &[],
        run: update::rollback,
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

pub const WAITING: Reference = Reference {
    name: "wait",
    png: include_bytes!("../../smartcoaster-core/tests/golden/monitoring/waiting.png"),
    rows: Reference::BELOW_STATUS_BAR,
};

/// A coaster with default settings measures the noise of its scale for about 2.5 s after a start, and stores it. Storing
/// another setting in that time can freeze, so tests wait until it is over. The wait can go once that is fixed, see
/// https://github.com/paulhampson/smart-coaster-fw/issues/148.
pub(crate) fn wait_until_scale_is_ready(coaster: &mut Coaster) -> Result<(), String> {
    coaster.pause(Duration::from_secs(4))
}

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
