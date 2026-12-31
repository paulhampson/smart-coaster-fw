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

//! What the tests need from a coaster, real or simulated.

use std::time::Duration;

/// What a line of the log means for the test that is running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Message,
    /// An error-level message. A test can expect some of these
    Error,
    /// The firmware stopped or restarted, or part of the log is missing. No test may expect it
    Fault,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub kind: Kind,
    pub text: String,
}

impl LogLine {
    pub fn fault(text: impl Into<String>) -> Self {
        Self {
            kind: Kind::Fault,
            text: text.into(),
        }
    }

    /// A panic is logged like any other error.
    pub fn error(text: String, message: &str) -> Self {
        let kind = if message.contains("panicked at") {
            Kind::Fault
        } else {
            Kind::Error
        };
        Self { kind, text }
    }
}

pub trait Device {
    /// Restarts the coaster, with nothing injected and no fault. Its time and its log start again.
    fn start(&mut self) -> Result<(), String>;

    /// The coaster's time since it was started.
    fn time(&self) -> Duration;

    /// Lets time pass on the coaster.
    fn pause(&mut self, time: Duration) -> Result<(), String>;

    /// Sends a test command, and gives the data lines of its reply.
    fn send(&mut self, command: &str) -> Result<Vec<String>, String>;

    /// 1 for each lit pixel, from left to right, then down. Gives nothing if there is no whole screen at the moment.
    fn screen(&mut self) -> Result<Option<Vec<u8>>, String>;

    /// What was logged since the last call.
    fn log(&mut self) -> Vec<LogLine>;
}
