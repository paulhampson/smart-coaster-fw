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

use smartcoaster_on_target::evidence::Evidence;
use smartcoaster_on_target::runner::{Outcome, Test, run};
use smartcoaster_on_target::simulated::Simulated;
use smartcoaster_on_target::suite;
use std::fs;
use std::path::Path;

fn run_on_simulated_coaster(name: &str, tests: &[Test]) -> Vec<Outcome> {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("on-target")
        .join(name);
    let _ = fs::remove_dir_all(&folder);
    let program = env!("CARGO_BIN_EXE_smartcoaster-sim");
    let mut coaster = Simulated::new(program, &folder.join("coaster"));
    let evidence = Evidence::create(&folder.join("evidence")).unwrap();
    run(tests, &mut coaster, &evidence, &mut |_| {})
}

#[test]
fn every_on_target_test_passes() {
    let outcomes = run_on_simulated_coaster("suite", suite::TESTS);
    assert_eq!(outcomes.len(), suite::TESTS.len());
    for outcome in outcomes {
        assert_eq!(outcome.problems, [""; 0], "{}", outcome.id);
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
        problems: vec!["the coaster did not start".into()],
    };
    let results = suite::self_check_results(&suite::SELF_CHECK.map(|test| failed(test.id)));
    assert_eq!(results, [("Error message", false), ("Panic", false)]);
}
