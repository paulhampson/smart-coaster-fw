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

//! A pretend coaster that does what a test tells it to.

#![allow(
    dead_code,
    reason = "each test program uses a different part of this module"
)]

use smartcoaster_on_target::device::{Device, LogLine};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const BLANK: [u8; 128 * 64] = [0; 128 * 64];

#[derive(Default)]
pub struct Pretend {
    pub time: Duration,
    pub starts: usize,
    pub sent: Vec<String>,
    /// What it logs, and at what time
    pub log: Vec<(Duration, LogLine)>,
    /// What it shows from a time on
    pub screens: Vec<(Duration, Vec<u8>)>,
    pub cannot_start: bool,
}

impl Device for Pretend {
    fn start(&mut self) -> Result<(), String> {
        self.time = Duration::ZERO;
        self.starts += 1;
        if self.cannot_start {
            return Err("there is no probe".into());
        }
        Ok(())
    }

    fn time(&self) -> Duration {
        self.time
    }

    fn pause(&mut self, time: Duration) -> Result<(), String> {
        self.time += time;
        Ok(())
    }

    fn send(&mut self, command: &str) -> Result<Vec<String>, String> {
        self.sent.push(command.into());
        match command {
            "status" => Ok(vec![
                "state=Monitoring substate=WaitingForActivity layout=1".into(),
            ]),
            _ => Err("refused: unknown-command".into()),
        }
    }

    fn screen(&mut self) -> Result<Option<Vec<u8>>, String> {
        let shown = self.screens.iter().rev();
        let mut shown = shown.filter(|(from, _)| *from <= self.time);
        Ok(shown.next().map(|(_, screen)| screen.clone()))
    }

    fn log(&mut self) -> Vec<LogLine> {
        let now = self.time;
        let due = self.log.extract_if(.., |(time, _)| *time <= now);
        due.map(|(_, line)| line).collect()
    }
}

/// A folder that does not exist yet. Each test needs a name of its own.
pub fn new_folder(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = fs::remove_dir_all(&folder);
    folder
}
