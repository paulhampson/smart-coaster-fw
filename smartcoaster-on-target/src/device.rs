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

use crate::release::Release;
use crate::update::Updates;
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

/// One of the two programs on the coaster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Image {
    Bootloader,
    Application,
}

/// How a serial port on USB describes itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UsbPort {
    /// The vendor and product IDs
    pub id: (u16, u16),
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    /// For the computer to open it
    pub name: String,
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

    /// Restarts the coaster during a test, with the button pressed from the moment that the bootloader can read it. It
    /// keeps what it has stored. Its time starts then.
    fn start_with_button_pressed(&mut self) -> Result<(), String>;

    fn press_button(&mut self) -> Result<(), String>;

    fn release_button(&mut self) -> Result<(), String>;

    /// The test is about to make the firmware restart by itself, into the bootloader. That one restart is no fault.
    /// The time goes on.
    fn expect_restart(&mut self);

    /// Turns the encoder by one step.
    fn turn(&mut self, clockwise: bool) -> Result<(), String>;

    /// The screen of the application. Gives nothing if there is no whole one at the moment.
    fn screen(&mut self) -> Result<Option<Screen>, String>;

    /// What was logged since the last call.
    fn log(&mut self) -> Vec<LogLine>;

    /// Whether [`Device::log`] has given a message of this image since the last start or restart.
    fn has_logged(&self, image: Image) -> bool;

    /// The memory in which the bootloader keeps its screen, and more. See [`crate::bootloader_screen`].
    fn bootloader_screen_memory(&mut self) -> Result<Vec<u8>, String>;

    /// The serial ports on USB, of any device.
    fn usb_ports(&mut self) -> Result<Vec<UsbPort>, String>;

    /// Opens a port and closes it again.
    fn open_usb_port(&mut self, name: &str) -> Result<(), String>;

    /// What the files that are tested should be. Nothing if they are not those of a release.
    fn release(&self) -> Option<&Release>;

    /// For the tests that replace the firmware. Only a coaster with the files for them can do that.
    fn updates(&mut self) -> Result<&mut dyn Updates, String> {
        Err("this coaster cannot be updated".into())
    }
}
