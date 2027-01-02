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
use smartcoaster_on_target::real::{Files, RealCoaster, UpdateFiles};
use smartcoaster_on_target::release::{PreviousFiles, ReleaseFiles};
use smartcoaster_on_target::runner::{Outcome, UpdateFile, run};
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
    let (files, tested) = match &options.release {
        Some(release) => {
            let folder = release.folder.display().to_string();
            let files = ReleaseFiles::read(&release.folder, &release.commit)?;
            println!("Release:    {folder}");
            println!("Commit:     {}", release.commit);
            (
                Files::Release(Box::new(files)),
                [("release", folder), ("commit", release.commit.clone())],
            )
        }
        None => {
            let bootloader = options.bootloader.display().to_string();
            let image = options.image.display().to_string();
            println!("Bootloader: {bootloader}");
            println!("Test image: {image}");
            (
                Files::read_built(&options.bootloader, &options.image)?,
                [("bootloader", bootloader), ("test image", image)],
            )
        }
    };
    let update_files = read_update_files(options)?;
    println!("Evidence:   {}", folder.display());

    println!("Flashing the coaster and erasing its settings and history");
    let mut coaster = RealCoaster::flash(files, update_files)?;
    let outcomes = run(&options.tests(), &mut coaster, &evidence, &mut |line| {
        println!("{line}");
    });
    let [first, second] = tested;
    let properties = [first, second, ("power", POWER.to_string())];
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

/// Those that were given.
fn read_update_files(options: &Options) -> Result<UpdateFiles, String> {
    let mut files = UpdateFiles::default();
    if let Some(folder) = options.update_file(UpdateFile::Previous) {
        files.previous = Some(PreviousFiles::read(folder)?);
        println!("Previous:   {}", folder.display());
    }
    if let Some(loader) = options.update_file(UpdateFile::Loader) {
        let failed = |e| format!("cannot read {}: {e}", loader.display());
        files.loader = Some(loader.canonicalize().map_err(failed)?);
    }
    if let Some(elf) = options.update_file(UpdateFile::NeverConfirms) {
        let failed = |e| format!("cannot read {}: {e}", elf.display());
        files.never_confirms = Some(std::fs::read(elf).map_err(failed)?);
    }
    Ok(files)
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
