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

//! The options of the program, and the list of tests.

use smartcoaster_on_target::options::{Action, Options};
use smartcoaster_on_target::suite;
use std::collections::BTreeSet;
use std::path::Path;

fn parse(args: &str) -> Result<Options, String> {
    Options::parse(args.split_ascii_whitespace().map(String::from))
}

#[test]
fn a_run_needs_both_firmware_files() {
    let options = parse("--image app --bootloader boot --evidence out --only HT-01").unwrap();
    assert_eq!(options.bootloader, Path::new("boot"));
    assert_eq!(options.image, Path::new("app"));
    assert_eq!(options.evidence.as_deref(), Some(Path::new("out")));
    assert_eq!(options.action, Action::Run(Some("HT-01".into())));
    assert!(parse("--image app").unwrap_err().contains("--bootloader"));
    assert!(parse("--bootloader boot").unwrap_err().contains("--image"));
}

#[test]
fn a_list_needs_no_files() {
    assert_eq!(parse("--list").unwrap().action, Action::List);
    assert_eq!(parse("--help").unwrap().action, Action::Help);
}

#[test]
fn wrong_options_are_refused() {
    let files = "--image app --bootloader boot";
    assert_eq!(
        parse(&format!("{files} --only HT-99")).unwrap_err(),
        "there is no test HT-99"
    );
    for wrong in ["--other", "--only", "HT-01", "--self-check --only HT-01"] {
        assert!(parse(&format!("{files} {wrong}")).is_err(), "{wrong}");
    }
    assert_eq!(
        parse(&format!("{files} --self-check")).unwrap().action,
        Action::SelfCheck
    );
}

/// Section 9 of the plan says which on-target tests show a requirement.
#[test]
fn the_plan_names_every_test_for_its_requirements() {
    const PLAN: &str = include_str!("../../docs/VERIFICATION_PLAN.md");
    let mut ids = BTreeSet::new();
    assert!(!suite::TESTS.is_empty());
    for test in suite::TESTS {
        assert!(ids.insert(test.id), "{} is there twice", test.id);
        assert!(!test.requirements.is_empty(), "{}", test.id);
        for requirement in test.requirements {
            let start = format!("| {requirement} |");
            let row = PLAN.lines().find(|line| line.starts_with(&start));
            let row = row.unwrap_or_else(|| panic!("no row for {requirement}"));
            let on_target = row.trim_end_matches([' ', '|']).rsplit('|').next();
            let named = on_target.unwrap().split(',').any(|id| id.trim() == test.id);
            assert!(named, "{row} does not name {}", test.id);
        }
    }
}
