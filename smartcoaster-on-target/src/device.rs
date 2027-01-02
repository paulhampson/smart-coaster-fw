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

/// Looks for a screen. To read a whole one takes longer than to draw it, so only new ones are read.
#[derive(Default)]
pub struct Watch {
    last_frame: Option<u32>,
}

impl Watch {
    /// How often to look
    pub const PERIOD: Duration = Duration::from_millis(5);

    pub fn is_shown(
        &mut self,
        frame: Option<u32>,
        screen: impl FnOnce() -> Result<Option<Screen>, String>,
        is_wanted: &mut dyn FnMut(&Screen) -> bool,
    ) -> Result<bool, String> {
        if frame.is_none() || frame == self.last_frame {
            return Ok(false);
        }
        let Some(screen) = screen()? else {
            return Ok(false);
        };
        // The display can turn on without a new frame
        self.last_frame = frame.filter(|_| screen.is_on);
        Ok(screen.is_on && is_wanted(&screen))
    }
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

    /// The number of the present frame of the application's screen, which is quicker to read than the screen. It changes
    /// with each frame. Gives nothing if there is no whole one at the moment.
    fn frame(&mut self) -> Result<Option<u32>, String>;

    /// Sends a command, and gives its reply and the time from just before that until a wanted screen was read, with the
    /// display on. The time can be a little too long, but never too short. It is `None` if the screen did not come within
    /// the limit.
    fn time_to_screen(
        &mut self,
        command: &str,
        limit: Duration,
        is_wanted: &mut dyn FnMut(&Screen) -> bool,
    ) -> Result<(Vec<String>, Option<Duration>), String> {
        let (start, mut watch) = (self.time(), Watch::default());
        let reply = self.send(command)?;
        loop {
            let frame = self.frame()?;
            if watch.is_shown(frame, || self.screen(), is_wanted)? {
                return Ok((reply, Some(self.time() - start)));
            }
            if self.time() - start > limit {
                return Ok((reply, None));
            }
            self.pause(Watch::PERIOD)?;
        }
    }

    /// How many requests had to be sent again so far, because no reply came.
    fn repeats(&self) -> u32 {
        0
    }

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
}
