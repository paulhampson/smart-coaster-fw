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
use smartcoaster_on_target::runner::UpdateFile;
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

const COMMIT: &str = "92e4150d0c75f104b26a91e937ae77331cb98634";

#[test]
fn a_release_needs_its_folder_and_the_whole_commit() {
    let options = parse(&format!("--release files --commit {COMMIT} --only RT-01")).unwrap();
    let release = options.release.unwrap();
    assert_eq!(release.folder, Path::new("files"));
    assert_eq!(release.commit, COMMIT);
    for (wrong, reason) in [
        ("--release files", "--commit is missing"),
        (
            "--release files --commit 92e4150",
            "--commit needs the whole hash, with 40 characters",
        ),
        (
            "--image app --bootloader boot --commit 92e4150",
            "--commit needs --release",
        ),
    ] {
        assert_eq!(parse(wrong).unwrap_err(), reason);
    }
    for other in ["--image app", "--bootloader boot", "--self-check"] {
        let args = format!("--release files --commit {COMMIT} {other}");
        assert_eq!(
            parse(&args).unwrap_err(),
            format!("{other} cannot be used with --release")
                .replace(" app", "")
                .replace(" boot", "")
        );
    }
}

#[test]
fn each_kind_of_firmware_gets_its_own_tests() {
    let ids = |args: &str| -> Vec<&str> {
        let tests = parse(args).unwrap().tests();
        tests.iter().map(|test| test.id).collect()
    };
    let (built, release) = (
        "--image app --bootloader boot",
        format!("--release files --commit {COMMIT}"),
    );
    assert_eq!(
        ids(built),
        [
            "HT-01", "HT-02", "HT-03", "HT-04", "HT-05", "HT-06", "HT-07", "HT-09", "HT-10",
            "HT-11", "HT-12", "HT-17"
        ]
    );
    let files = "--previous old --loader tool --never-confirms fixture";
    assert_eq!(
        ids(&format!("{release} {files}")),
        [
            "RT-01", "RT-02", "RT-03", "RT-04", "RT-05", "RT-06", "RT-07", "RT-08", "RT-09"
        ]
    );
    assert_eq!(ids(&format!("{release} --only RT-03")), ["RT-03"]);
    assert_eq!(ids(&format!("{built} --self-check")).len(), 2);

    let error = |args: String| parse(&args).unwrap_err();
    assert_eq!(
        error(format!("{built} --only RT-01")),
        "RT-01 needs --release"
    );
    assert_eq!(
        error(format!("{release} --only HT-01")),
        "HT-01 cannot be used with --release"
    );
}

#[test]
fn the_tests_of_updates_need_more_files() {
    let release = format!("--release files --commit {COMMIT}");
    let error = |args: &str| parse(&format!("{release} {args}")).unwrap_err();
    assert_eq!(
        error("--loader tool --never-confirms fixture"),
        "RT-04 and RT-07 need --previous"
    );
    assert_eq!(
        error("--previous old --never-confirms fixture"),
        "RT-04, RT-05, RT-06, RT-07 and RT-08 need --loader"
    );
    assert_eq!(
        error("--previous old --loader tool"),
        "RT-05 and RT-08 need --never-confirms"
    );
    assert_eq!(error("--only RT-06 --previous old"), "RT-06 needs --loader");

    let options = parse(&format!("{release} --only RT-06 --loader tool")).unwrap();
    assert_eq!(
        options.update_file(UpdateFile::Loader),
        Some(Path::new("tool"))
    );
    assert_eq!(options.update_file(UpdateFile::Previous), None);

    for option in ["--previous", "--loader", "--never-confirms"] {
        let args = format!("--image app --bootloader boot {option} file");
        assert_eq!(
            parse(&args).unwrap_err(),
            format!("{option} needs --release")
        );
    }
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
