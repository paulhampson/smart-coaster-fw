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

//! SIM-OT: the on-target tests run on the simulated coaster, and notice when its firmware fails.

use smartcoaster_on_target::clock::clock;
use smartcoaster_on_target::coaster::Coaster;
use smartcoaster_on_target::evidence::Evidence;
use smartcoaster_on_target::release::{Release, Versions};
use smartcoaster_on_target::runner::{Outcome, Test, Tests, run};
use smartcoaster_on_target::simulated::Simulated;
use smartcoaster_on_target::suite;
use std::fs;
use std::path::Path;
use std::time::Duration;

fn run_on_simulated_coaster(name: &str, tests: &[Test]) -> Vec<Outcome> {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("on-target")
        .join(name);
    let _ = fs::remove_dir_all(&folder);
    let program = env!("CARGO_BIN_EXE_smartcoaster-sim");
    let mut coaster = Simulated::new(program, &folder.join("coaster"));
    coaster.release = Some(release());
    let evidence = Evidence::create(&folder.join("evidence")).unwrap();
    run(tests, &mut coaster, &evidence, &mut |line| {
        println!("{line}")
    })
}

/// What the simulated coaster says about itself.
fn release() -> Release {
    Release {
        wrong_files: Vec::new(),
        commit: "abc1234000000000000000000000000000000000".into(),
        versions: Versions {
            package: "2026.2.0".into(),
            application: "1.2.3".into(),
            bootloader: "0.5.0".into(),
            license: "GPL-3.0".into(),
        },
    }
}

/// The simulated coaster has no bootloader and no USB.
const NEED_A_REAL_COASTER: [&str; 2] = ["RT-03", "RT-09"];

#[test]
fn every_on_target_test_passes() {
    let mut tests = suite::TESTS.to_vec();
    tests.retain(|test| !NEED_A_REAL_COASTER.contains(&test.id));
    assert_eq!(tests.len(), suite::TESTS.len() - NEED_A_REAL_COASTER.len());
    let outcomes = run_on_simulated_coaster("suite", &tests);
    assert_eq!(outcomes.len(), tests.len());
    for outcome in outcomes {
        assert_eq!(outcome.problems, [""; 0], "{}", outcome.id);
    }
}

/// A real coaster keeps its history from one test to the next.
#[test]
fn the_led_test_passes_just_after_a_drink_in_another_test() {
    fn run_of(id: &str, coaster: &mut Coaster) -> Result<(), String> {
        let test = suite::TESTS.iter().find(|test| test.id == id);
        (test.expect("there is a test with this ID").run)(coaster)
    }
    let test = Test {
        id: "T-03",
        name: "A drink, then the LEDs",
        requirements: &[],
        needs: Tests::TestImage,
        limit: Duration::from_secs(400),
        expected_errors: &[],
        run: |coaster| {
            run_of("HT-04", coaster)?;
            coaster.restart()?;
            run_of("HT-15", coaster)
        },
    };
    for outcome in run_on_simulated_coaster("drink-then-leds", &[test]) {
        assert_eq!(outcome.problems, [""; 0], "{:?}", outcome.notes);
    }
}

#[test]
fn a_restart_keeps_the_settings_and_the_next_test_starts_without_them() {
    fn stored(coaster: &mut Coaster) -> Result<String, String> {
        Ok(coaster.send("setting get target-daily")?.join(" "))
    }
    let test = Test {
        id: "T-01",
        name: "Restarts",
        requirements: &[],
        needs: Tests::TestImage,
        limit: Duration::from_secs(15),
        expected_errors: &[],
        run: |coaster| {
            let before = stored(coaster)?;
            coaster.pause(Duration::from_secs(4))?;
            coaster.send("setting set target-daily 1234")?;
            coaster.restart()?;
            coaster.pause(Duration::from_secs(1))?;
            let after = stored(coaster)?;
            if coaster.time() < Duration::from_secs(5) {
                return Err("its time started again, so the time limit would too".into());
            }
            coaster.note(format!("{before} {after}"));
            Ok(())
        },
    };
    let outcomes = run_on_simulated_coaster("restart", &[test.clone(), test]);
    for outcome in outcomes {
        assert_eq!(outcome.problems, [""; 0]);
        assert_eq!(outcome.notes.len(), 1);
        let (before, after) = outcome.notes[0].split_once(' ').unwrap();
        assert_ne!(before, "1234", "the last test changed it");
        assert_eq!(after, "1234");
    }
}

#[test]
fn an_error_message_and_a_panic_each_fail_a_test() {
    let outcomes = run_on_simulated_coaster("self-check", &suite::SELF_CHECK);
    let results = suite::self_check_results(&outcomes);
    assert_eq!(results, [("Error message", true), ("Panic", true)]);
}

#[test]
fn the_self_check_does_not_accept_a_failure_for_another_reason() {
    let failed = |id| Outcome {
        id,
        name: "",
        time: Default::default(),
        notes: Vec::new(),
        problems: vec!["the coaster did not start".into()],
    };
    let results = suite::self_check_results(&suite::SELF_CHECK.map(|test| failed(test.id)));
    assert_eq!(results, [("Error message", false), ("Panic", false)]);
}

#[test]
fn time_goes_on_while_a_command_takes_time() {
    let test = Test {
        id: "T-02",
        name: "Time",
        requirements: &[],
        needs: Tests::TestImage,
        limit: Duration::from_secs(60),
        expected_errors: &[],
        run: |coaster| {
            coaster.pause(Duration::from_secs(2))?;
            let (time, start) = (coaster.time(), clock(coaster)?);
            for command in ["btn click"; 30].into_iter().chain([
                "btn hold 5000",
                "enc 40",
                "enc -50 10",
                "enc 50 5",
            ]) {
                coaster.send(command)?;
            }
            // By the coaster's own clock, which has whole seconds
            let passed = (clock(coaster)? - start).num_seconds() as f64;
            let counted = (coaster.time() - time).as_secs_f64();
            coaster.note(format!("{passed} s passed, {counted} s counted"));
            match (passed - counted).abs() <= 1.0 {
                true => Ok(()),
                false => Err("the time is wrong".into()),
            }
        },
    };
    for outcome in run_on_simulated_coaster("time", &[test]) {
        assert_eq!(outcome.problems, [""; 0], "{:?}", outcome.notes);
    }
}
