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

/// What the display was sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    /// 1 for each lit pixel, from left to right, then down
    pub pixels: Vec<u8>,
    /// While the display is off, nobody can see the pixels
    pub is_on: bool,
}

pub trait Device {
    /// Restarts the coaster, with default settings, nothing injected and no fault. Its time and its log start again.
    fn start(&mut self) -> Result<(), String>;

    /// Restarts the coaster during a test, as if it was turned off and on. It keeps what it has stored. Its time and its
    /// log go on.
    fn restart(&mut self) -> Result<(), String>;

    /// The coaster's time since [`Device::start`].
    fn time(&self) -> Duration;

    /// Lets time pass on the coaster.
    fn pause(&mut self, time: Duration) -> Result<(), String>;

    /// Sends a test command, and gives the data lines of its reply.
    fn send(&mut self, command: &str) -> Result<Vec<String>, String>;

    /// Gives nothing if there is no whole screen at the moment.
    fn screen(&mut self) -> Result<Option<Screen>, String>;

    /// What was logged since the last call.
    fn log(&mut self) -> Vec<LogLine>;

    /// Whether [`Device::log`] has given a message of the application since the start. The bootloader does not count.
    fn has_logged(&self) -> bool;
}
