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

//! The options of the program.

use crate::runner::{Test, Tests};
use crate::suite;
use std::path::PathBuf;

pub const USAGE: &str = "\
Usage: smartcoaster-on-target --bootloader <file> --image <file> [options]
       smartcoaster-on-target --release <folder> --commit <hash> [options]
       smartcoaster-on-target --list

Tests a real coaster through a debug probe and USB. It erases the coaster's settings and history.

  --bootloader <file>  ELF file of the bootloader
  --image <file>       ELF file of the test image
  --release <folder>   Test the files of a release instead: .bin and .elf of both images, and SHA256SUMS
  --commit <hash>      With --release: the commit that the files must be from
  --evidence <folder>  Where to put the evidence. It must be new or empty
  --only <test>        Run one test, such as HT-01
  --self-check         Make the coaster log an error and panic, and check that both are noticed
  --list               List the tests
  --help               Show this text

If there is more than one debug probe, PROBE_RS_PROBE chooses one, as vendor:product:serial.";

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Help,
    List,
    /// All the tests, or the one with this ID
    Run(Option<String>),
    SelfCheck,
}

/// Where the files of a release are, and the commit they must be from.
#[derive(Debug, PartialEq, Eq)]
pub struct ReleaseFolder {
    pub folder: PathBuf,
    pub commit: String,
}

#[derive(Debug)]
pub struct Options {
    pub bootloader: PathBuf,
    pub image: PathBuf,
    /// If given, the two files above are not
    pub release: Option<ReleaseFolder>,
    pub evidence: Option<PathBuf>,
    pub action: Action,
}

impl Options {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let (mut bootloader, mut image, mut evidence) = (None, None, None);
        let (mut release, mut commit) = (None, None);
        let mut action = None;
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or(format!("{arg} needs a value"));
            let chosen = match arg.as_str() {
                "--bootloader" => {
                    bootloader = Some(PathBuf::from(value()?));
                    continue;
                }
                "--image" => {
                    image = Some(PathBuf::from(value()?));
                    continue;
                }
                "--release" => {
                    release = Some(PathBuf::from(value()?));
                    continue;
                }
                "--commit" => {
                    commit = Some(value()?);
                    continue;
                }
                "--evidence" => {
                    evidence = Some(PathBuf::from(value()?));
                    continue;
                }
                "--only" => {
                    let id = value()?;
                    if !suite::TESTS.iter().any(|test| test.id == id) {
                        return Err(format!("there is no test {id}"));
                    }
                    Action::Run(Some(id))
                }
                "--self-check" => Action::SelfCheck,
                "--list" => Action::List,
                "--help" => Action::Help,
                _ => return Err(format!("unknown option {arg}")),
            };
            if action.replace(chosen).is_some() {
                return Err(
                    "--only, --self-check, --list and --help cannot be used together".into(),
                );
            }
        }

        let action = action.unwrap_or(Action::Run(None));
        let is_run = !matches!(action, Action::List | Action::Help);
        let needs_files = is_run && release.is_none();
        if release.is_some() {
            for (option, is_used) in [
                ("--bootloader", bootloader.is_some()),
                ("--image", image.is_some()),
                ("--self-check", action == Action::SelfCheck),
            ] {
                if is_used {
                    return Err(format!("{option} cannot be used with --release"));
                }
            }
        } else if commit.is_some() {
            return Err("--commit needs --release".into());
        }
        let release = match release {
            Some(folder) => Some(ReleaseFolder {
                folder,
                commit: whole_commit(commit)?,
            }),
            None => None,
        };
        if let Action::Run(Some(id)) = &action {
            let is_chosen = |test: &&Test| test.id == id;
            let test = suite::TESTS.iter().find(is_chosen).expect("it was checked");
            match (test.needs, &release) {
                (Tests::Release, None) => return Err(format!("{id} needs --release")),
                (Tests::TestImage, Some(_)) => {
                    return Err(format!("{id} cannot be used with --release"));
                }
                _ => {}
            }
        }
        let file = |file: Option<PathBuf>, name| match file {
            None if needs_files => Err(format!("{name} is missing")),
            file => Ok(file.unwrap_or_default()),
        };
        Ok(Self {
            bootloader: file(bootloader, "--bootloader")?,
            image: file(image, "--image")?,
            release,
            evidence,
            action,
        })
    }

    /// The tests to run, in their order.
    pub fn tests(&self) -> Vec<Test> {
        let needs = if self.release.is_some() {
            Tests::Release
        } else {
            Tests::TestImage
        };
        let tests = suite::TESTS.iter().filter(|test| test.needs == needs);
        match &self.action {
            Action::List | Action::Help => Vec::new(),
            Action::SelfCheck => suite::SELF_CHECK.to_vec(),
            Action::Run(None) => tests.cloned().collect(),
            Action::Run(Some(id)) => tests.filter(|test| test.id == id).cloned().collect(),
        }
    }
}

fn whole_commit(commit: Option<String>) -> Result<String, String> {
    let commit = commit.ok_or("--commit is missing")?;
    if commit.len() != 40 || !commit.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("--commit needs the whole hash, with 40 characters".into());
    }
    Ok(commit.to_lowercase())
}
