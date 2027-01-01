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

//! The simulated coaster, for trying the tests without a real one.

use crate::device::{Device, Kind, LogLine, Screen};
use smartcoaster_sim::{Coaster, Failure, screen_from_dump};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct Simulated {
    program: String,
    folder: PathBuf,
    coaster: Option<Coaster>,
    starts: usize,
    time: Duration,
    /// How much of its log was given already, in bytes
    logged: usize,
}

impl Simulated {
    /// `program` is `smartcoaster-sim`. It keeps its files in `folder`.
    pub fn new(program: &str, folder: &Path) -> Self {
        Self {
            program: program.into(),
            folder: folder.into(),
            coaster: None,
            starts: 0,
            time: Duration::ZERO,
            logged: 0,
        }
    }
}

impl Device for Simulated {
    /// Each start is a new coaster, because one that has panicked cannot be started again.
    fn start(&mut self) -> Result<(), String> {
        self.coaster = None;
        self.starts += 1;
        self.time = Duration::ZERO;
        self.logged = 0;
        let folder = self.folder.join(self.starts.to_string());
        self.coaster = Some(Coaster::start(&self.program, &folder));
        Ok(())
    }

    fn restart(&mut self) -> Result<(), String> {
        let coaster = self.coaster.as_mut().ok_or("it was not started")?;
        coaster.restart();
        Ok(())
    }

    fn time(&self) -> Duration {
        self.time
    }

    fn pause(&mut self, time: Duration) -> Result<(), String> {
        self.send(&format!("sim advance {}", time.as_secs_f64()))?;
        self.time += time;
        Ok(())
    }

    fn send(&mut self, command: &str) -> Result<Vec<String>, String> {
        let coaster = self.coaster.as_mut().ok_or("it was not started")?;
        coaster.commands.send(command).map_err(describe)
    }

    fn screen(&mut self) -> Result<Option<Screen>, String> {
        let pixels = screen_from_dump(&self.send("display dump")?);
        let info = self.send("display info")?.join(" ");
        let is_on = info.split(' ').any(|value| value == "on=true");
        Ok(Some(Screen { pixels, is_on }))
    }

    fn log(&mut self) -> Vec<LogLine> {
        let Some(coaster) = &self.coaster else {
            return Vec::new();
        };
        let log = coaster.log();
        let new = &log[self.logged..];
        // The rest of the last line may still come
        let mut new = new
            .split_inclusive('\n')
            .filter(|line| line.ends_with('\n'));
        let mut lines = Vec::new();
        while let Some(line) = new.next() {
            let mut text = line.trim_end().to_string();
            let mut length = line.len();
            if line.contains("panicked at") {
                // What the panic says is on a line of its own
                let Some(message) = new.next() else {
                    break;
                };
                text = format!("{text} {}", message.trim_end());
                length += message.len();
            }
            self.logged += length;
            lines.push(classify(&text));
        }
        lines
    }

    fn has_logged(&self) -> bool {
        self.logged > 0
    }
}

fn classify(line: &str) -> LogLine {
    if let Some(message) = line.strip_prefix("ERROR ") {
        LogLine::error(message.into(), message)
    } else if line.contains("panicked at") {
        LogLine::fault(line)
    } else {
        LogLine {
            kind: Kind::Message,
            text: line.into(),
        }
    }
}

/// Why a command failed, for a person.
pub(crate) fn describe(failure: Failure) -> String {
    match failure {
        Failure::Refused(reason) => format!("refused: {reason}"),
        Failure::Closed => "the connection closed".into(),
        Failure::TimedOut => "no reply".into(),
    }
}
