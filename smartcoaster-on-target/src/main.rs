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

//! Runs the tests on the coaster that is connected. `cargo xtask on-target` builds everything and starts this.

use chrono::DateTime;
use smartcoaster_on_target::evidence::Evidence;
use smartcoaster_on_target::options::{Action, Options, USAGE};
use smartcoaster_on_target::real::RealCoaster;
use smartcoaster_on_target::runner::{Outcome, Test, run};
use smartcoaster_on_target::suite;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::SystemTime;

const POWER: &str = "A reset by the debug probe stood in for turning the power off and on";

fn main() -> ExitCode {
    let options = match Options::parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(e) => {
            eprintln!("Error: {e}");
            return ExitCode::FAILURE;
        }
    };
    if options.action == Action::Help {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if options.action == Action::List {
        for test in suite::TESTS {
            println!(
                "{} {} ({})",
                test.id,
                test.name,
                test.requirements.join(", ")
            );
        }
        return ExitCode::SUCCESS;
    }
    match test_coaster(&options) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Gives whether everything is as it should be.
fn test_coaster(options: &Options) -> Result<bool, String> {
    let folder = options.evidence.clone().unwrap_or_else(new_folder);
    let evidence = Evidence::create(&folder)?;
    println!("Bootloader: {}", options.bootloader.display());
    println!("Test image: {}", options.image.display());
    println!("Evidence:   {}", folder.display());

    println!("Flashing the coaster and erasing its settings and history");
    let mut coaster = RealCoaster::flash(&options.bootloader, &options.image)?;
    let is_chosen = |test: &&Test| match &options.action {
        Action::Run(Some(id)) => test.id == id,
        _ => true,
    };
    let tests: Vec<Test> = match options.action {
        Action::SelfCheck => suite::SELF_CHECK.to_vec(),
        _ => suite::TESTS.iter().filter(is_chosen).cloned().collect(),
    };
    let outcomes = run(&tests, &mut coaster, &evidence, &mut |line| {
        println!("{line}");
    });
    let properties = [
        ("bootloader", options.bootloader.display().to_string()),
        ("test image", options.image.display().to_string()),
        ("power", POWER.to_string()),
    ];
    evidence.finish(&outcomes, &properties)?;

    let is_right = if options.action == Action::SelfCheck {
        report_self_check(&outcomes)
    } else {
        let failed = outcomes.iter().filter(|outcome| !outcome.passed()).count();
        println!("{} passed, {failed} failed", outcomes.len() - failed);
        failed == 0
    };
    println!("This is a trial run. {POWER}");
    Ok(is_right)
}

fn report_self_check(outcomes: &[Outcome]) -> bool {
    let results = suite::self_check_results(outcomes);
    for (name, is_right) in results {
        let result = if is_right {
            "reported as a failure, as it should be"
        } else {
            "NOT reported as it should be"
        };
        println!("{name}: {result}");
    }
    results.iter().all(|(_, is_right)| *is_right)
}

/// A folder named after the date and time, in UTC.
fn new_folder() -> PathBuf {
    let now = DateTime::from(SystemTime::now());
    let name: DateTime<chrono::Utc> = now;
    PathBuf::from("target/on-target").join(name.format("%Y-%m-%dT%H-%M-%S").to_string())
}
