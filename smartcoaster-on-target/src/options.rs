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

use crate::suite;
use std::path::PathBuf;

pub const USAGE: &str = "\
Usage: smartcoaster-on-target --bootloader <file> --image <file> [options]
       smartcoaster-on-target --list

Tests a real coaster through a debug probe and USB. It erases the coaster's settings and history.

  --bootloader <file>  ELF file of the bootloader
  --image <file>       ELF file of the test image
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

#[derive(Debug)]
pub struct Options {
    pub bootloader: PathBuf,
    pub image: PathBuf,
    pub evidence: Option<PathBuf>,
    pub action: Action,
}

impl Options {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let (mut bootloader, mut image, mut evidence) = (None, None, None);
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
        let needs_files = !matches!(action, Action::List | Action::Help);
        let file = |file: Option<PathBuf>, name| match file {
            None if needs_files => Err(format!("{name} is missing")),
            file => Ok(file.unwrap_or_default()),
        };
        Ok(Self {
            bootloader: file(bootloader, "--bootloader")?,
            image: file(image, "--image")?,
            evidence,
            action,
        })
    }
}
