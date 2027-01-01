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

//! What a test does with the coaster.

use crate::device::{Device, Kind, Screen};
use crate::evidence::TestFiles;
use crate::runner::Test;
use crate::screen_png::{difference, from_png};
use smartcoaster_core::hmi::display_recorder::WIDTH;
use std::time::Duration;

/// How often the log and the screen are looked at.
const STEP: Duration = Duration::from_millis(20);

/// What a call gives after the test has to stop. The reason is in the problems already.
const STOPPED: &str = "the test was stopped";

/// A screen that a test waits for.
pub struct Reference {
    pub name: &'static str,
    pub png: &'static [u8],
    /// Rows at the top that are not compared, because the time is in them
    pub rows_left_out: usize,
}

impl Reference {
    /// 1 for each lit pixel, from left to right, then down.
    pub fn screen(&self) -> Vec<u8> {
        from_png(self.png).unwrap_or_else(|| panic!("the image of {} is damaged", self.name))
    }
}

/// The coaster during one test. Each call also reads the log, and fails if the test has to stop.
pub struct Coaster<'a> {
    device: &'a mut dyn Device,
    files: TestFiles,
    test: &'a Test,
    problems: Vec<String>,
    notes: Vec<String>,
    is_stopped: bool,
}

impl<'a> Coaster<'a> {
    pub(crate) fn new(device: &'a mut dyn Device, files: TestFiles, test: &'a Test) -> Self {
        Self {
            device,
            files,
            test,
            problems: Vec::new(),
            notes: Vec::new(),
            is_stopped: false,
        }
    }

    /// The coaster's time since the test started it.
    pub fn time(&self) -> Duration {
        self.device.time()
    }

    /// Adds a problem, which fails the test, and lets it go on.
    pub fn problem(&mut self, problem: String) {
        self.problems.push(problem);
    }

    /// Adds a line about what was measured to the results.
    pub fn note(&mut self, note: String) {
        self.notes.push(note);
    }

    /// Turns the coaster off and on, as far as that can be done. What was injected is gone, and what it stored is not.
    pub fn restart(&mut self) -> Result<(), String> {
        self.check()?;
        let result = self.device.restart();
        self.check()?;
        result
    }

    /// One `name=value` pair from the reply to a command.
    pub fn value(&mut self, command: &str, name: &str) -> Result<String, String> {
        let reply = self.send(command)?.join(" ");
        let mut pairs = reply.split(' ').filter_map(|pair| pair.split_once('='));
        let pair = pairs.find(|(found, _)| *found == name);
        pair.map(|(_, value)| value.into())
            .ok_or(format!("no {name} in the reply to `{command}`: {reply}"))
    }

    pub fn pause(&mut self, time: Duration) -> Result<(), String> {
        self.pause_until(self.time() + time)
    }

    /// Waits until this long after the start.
    pub fn pause_until(&mut self, end: Duration) -> Result<(), String> {
        self.check()?;
        while let Some(left) = end.checked_sub(self.time()).filter(|left| !left.is_zero()) {
            let result = self.device.pause(left.min(STEP));
            // The log may say why the pause failed
            self.check()?;
            result?;
        }
        Ok(())
    }

    /// Sends a test command, and gives the data lines of its reply.
    pub fn send(&mut self, command: &str) -> Result<Vec<String>, String> {
        self.check()?;
        self.files.command(self.time(), '>', command)?;
        let result = self.device.send(command);
        let time = self.time();
        match &result {
            Ok(lines) => {
                for line in lines {
                    self.files.command(time, '<', line)?;
                }
            }
            Err(reason) => self.files.command(time, '<', reason)?,
        }
        self.check()?;
        result.map_err(|reason| format!("`{command}`: {reason}"))
    }

    /// Keeps the present screen with the evidence.
    pub fn save_screen(&mut self, name: &str) -> Result<(), String> {
        loop {
            if let Some(screen) = self.device.screen()? {
                return self.files.screen(name, &screen.pixels);
            }
            self.pause(STEP)?;
        }
    }

    /// Waits for a screen, with the display on, until this long after the start. Keeps it, or the closest one, with the evidence.
    pub fn wait_for_screen(&mut self, wanted: &Reference, end: Duration) -> Result<(), String> {
        let expected = wanted.screen();
        let left_out = wanted.rows_left_out * WIDTH;
        let mut closest: Option<(usize, Screen)> = None;
        loop {
            let screen = self.device.screen()?;
            if self.time() > end {
                break;
            }
            if let Some(screen) = screen {
                let pairs = screen.pixels.iter().zip(&expected).skip(left_out);
                let count = pairs.filter(|(a, e)| a != e).count();
                if count == 0 && screen.is_on {
                    return self.files.screen(wanted.name, &screen.pixels);
                }
                if closest.as_ref().is_none_or(|(least, _)| count < *least) {
                    closest = Some((count, screen));
                }
            }
            self.pause(STEP)?;
        }

        let detail = match closest {
            Some((count, screen)) => {
                let name = |kind| format!("{}-{kind}", wanted.name);
                self.files.screen(&name("closest"), &screen.pixels)?;
                let difference = difference(&expected, &screen.pixels).to_png();
                self.files.png(&name("difference"), &difference)?;
                let display = if screen.is_on {
                    ""
                } else {
                    ", but the display was off"
                };
                format!("The closest screen had {count} other pixels{display}")
            }
            None => "No whole screen was read".into(),
        };
        let (name, seconds) = (wanted.name, end.as_secs_f64());
        Err(format!("no {name} screen within {seconds} s. {detail}"))
    }

    /// Reads the log, and checks the time limit.
    fn check(&mut self) -> Result<(), String> {
        self.read_log();
        if !self.is_stopped && self.time() > self.test.limit {
            let limit = self.test.limit.as_secs_f64();
            self.problems
                .push(format!("the test took longer than {limit} s"));
            self.is_stopped = true;
        }
        if self.is_stopped {
            return Err(STOPPED.into());
        }
        Ok(())
    }

    fn read_log(&mut self) {
        for line in self.device.log() {
            if let Err(problem) = self.files.log(&line) {
                self.problems.push(problem);
            }
            let is_expected = |part: &&str| line.text.contains(*part);
            match line.kind {
                Kind::Error if !self.test.expected_errors.iter().any(is_expected) => {
                    self.problems
                        .push(format!("error in the log: {}", line.text));
                }
                Kind::Fault => {
                    self.problems.push(line.text);
                    self.is_stopped = true;
                }
                Kind::Error | Kind::Message => {}
            }
        }
    }

    /// Gives all the problems and notes, once the test has ended with this result.
    pub(crate) fn finish(mut self, result: Result<(), String>) -> (Vec<String>, Vec<String>) {
        // Time for what the firmware logs last to arrive
        const LAST_LOG: Duration = Duration::from_millis(100);
        let _ = self.check();
        let was_stopped = self.is_stopped;
        let _ = self.device.pause(LAST_LOG);
        self.read_log();
        if !self.device.has_logged() {
            // Every start logs something, so the log was not found, or the firmware was built without it
            let problem = "the application logged nothing, so its errors cannot be seen";
            self.problems.push(problem.into());
        }
        if let Err(problem) = result
            && !was_stopped
        {
            self.problems.insert(0, problem);
        }
        (self.problems, self.notes)
    }
}
