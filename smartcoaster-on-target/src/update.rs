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

//! What the tests of updates need from a coaster, besides the rest.

use crate::tool::{Announced, ToolResult};

/// The places in flash that `memory_common.x` gives.
pub const STATE: u32 = 0x1001_0000;
pub const ACTIVE: u32 = 0x1001_1000;
pub const PAGE: usize = 4096;
const ACTIVE_PAGES: usize = 512;

/// What a test starts from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installed {
    /// The bootloader and the application of the release before
    PreviousRelease,
    /// The bootloader that is tested, and the application of the release before
    PreviousApplication,
}

/// The images that the tests install with the tool.
#[derive(Clone, Debug, Default)]
pub struct Images {
    /// The application that is tested
    pub application: Vec<u8>,
    /// The application that never confirms that it started
    pub never_confirms: Vec<u8>,
}

pub trait Updates {
    /// Writes this to the coaster with the debug probe, and compares it. Erases what was stored, and then stores `data` at
    /// an address in flash. The coaster does not run until it is started again.
    fn install(&mut self, what: Installed, data: Option<(u32, Vec<u8>)>) -> Result<(), String>;

    /// Stops the tool, and puts the release back as [`Updates::install`] does. Works whatever the coaster is doing.
    fn recover(&mut self) -> Result<(), String>;

    fn images(&self) -> &Images;

    /// Restarts the coaster, and reads these parts of flash before the bootloader has done anything: an address and a size
    /// for each. The coaster then goes on. The log and the time are as after [`crate::device::Device::restart`].
    fn restart_and_read(&mut self, parts: &[(u32, usize)]) -> Result<Vec<Vec<u8>>, String>;

    /// Whether the application of the release before has logged something since the last start.
    fn previous_application_runs(&mut self) -> Result<bool, String>;

    /// The count of the application that never confirms that it started. Nothing if something else runs.
    fn never_confirms_count(&mut self) -> Result<Option<u32>, String>;

    /// Starts the command-line tool, which sends the image to the bootloader.
    fn start_tool(&mut self, port: &str, image: &[u8], announced: Announced) -> Result<(), String>;

    /// Gives nothing while the tool runs.
    fn tool_result(&mut self) -> Result<Option<ToolResult>, String>;

    fn stop_tool(&mut self);
}

/// The first 2 bytes of the bootloader's state, and one for each of its steps.
pub const STATE_SIZE: usize = 2 + STEPS;
/// Each page is copied twice
const STEPS: usize = ACTIVE_PAGES * 2;
const INSTALLING: u8 = 0xF0;

/// How much of an installation is done, in steps of [`progress_percent`]. Nothing if none is going on.
pub fn progress(state: &[u8]) -> Option<usize> {
    let done = state[2..].iter().take_while(|step| **step == 0).count();
    (state[0] == INSTALLING && done < STEPS).then_some(done)
}

pub fn progress_percent(steps: usize) -> usize {
    steps * 100 / STEPS
}
