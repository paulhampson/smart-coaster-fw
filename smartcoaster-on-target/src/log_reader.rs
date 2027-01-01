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

//! Keeps what the log thread finds until the test asks for it.

use crate::log_memory::Event;
use crate::runner::message;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// What the log thread found, to be decoded later.
#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    /// In the log of the image with this number
    Log(usize, Event),
    Fault(String),
}

/// Stops at the first fault, and reads again after the next start.
#[derive(Default)]
pub struct LogReader {
    found: Vec<Found>,
    /// The log is not read before the first start, nor after the probe or the firmware has failed
    is_reading: bool,
    expects_restart: bool,
}

impl LogReader {
    /// Forgets what was found before.
    pub fn start(&mut self) {
        self.found.clear();
        self.is_reading = true;
        self.expects_restart = false;
    }

    /// The next restart was caused by the test, so it is not reported.
    pub fn expect_restart(&mut self) {
        self.expects_restart = true;
    }

    pub fn stop(&mut self) {
        self.is_reading = false;
    }

    /// What was found since the last call.
    pub fn take(&mut self) -> Vec<Found> {
        let mut found = std::mem::take(&mut self.found);
        if self.expects_restart {
            let is_restart = |found: &Found| matches!(found, Found::Log(_, Event::Restarted));
            if let Some(position) = found.iter().position(is_restart) {
                found.remove(position);
                self.expects_restart = false;
            }
        }
        found
    }

    /// Lets `look` add what is new. It gives a fault if there is nothing more to come.
    ///
    /// A panic in it is a fault too. It must not end the log thread, or later tests would pass with nobody reading the
    /// log.
    pub fn poll(&mut self, look: impl FnOnce(&mut Vec<Found>) -> Result<Option<String>, String>) {
        if !self.is_reading {
            return;
        }
        let found = &mut self.found;
        let fault = match catch_unwind(AssertUnwindSafe(|| look(found))) {
            Ok(Ok(fault)) => fault,
            Ok(Err(e)) => Some(format!("the debug probe could not read the log: {e}")),
            Err(panic) => {
                let message = message(panic.as_ref());
                Some(format!(
                    "the log could not be read, because the program panicked: {message}"
                ))
            }
        };
        if let Some(fault) = fault {
            self.is_reading = false;
            self.found.push(Found::Fault(fault));
        }
    }
}
