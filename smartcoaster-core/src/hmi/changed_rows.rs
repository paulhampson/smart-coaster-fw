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

//! Leaves out rows of a redraw that the display already holds, because sending them takes most of the time.
//!
//! It sits between the [`Recorder`](crate::hmi::display_recorder::Recorder) and the display's I2C interface.

use crate::hmi::display_recorder::{DisplayMirror, PAGES};
use sh1106::interface::DisplayInterface;

/// Sends a row only if it has changed, if it is not known what the display holds, or if it is its turn to be repaired.
///
/// The driver must send whole rows, one at a time and from top to bottom, as `GraphicsMode` does.
pub struct ChangedRows<DI> {
    display: DI,
    /// What the display accepted. The recorder updates it after each row.
    mirror: &'static DisplayMirror,
    page: usize,
    /// Whether the last write of each row reached the display
    is_known: [bool; PAGES],
    /// The row that the next redraw sends even if it has not changed, in case the picture was disturbed
    repair: usize,
}

impl<DI: DisplayInterface> ChangedRows<DI> {
    /// `mirror` must be the one of the recorder in front of this.
    pub fn new(display: DI, mirror: &'static DisplayMirror) -> Self {
        Self {
            display,
            mirror,
            page: 0,
            is_known: [false; PAGES],
            repair: 0,
        }
    }
}

impl<DI: DisplayInterface> DisplayInterface for ChangedRows<DI> {
    type Error = DI::Error;

    fn init(&mut self) -> Result<(), Self::Error> {
        self.display.init()
    }

    fn send_commands(&mut self, command: &[u8]) -> Result<(), Self::Error> {
        self.display.send_commands(command)?;
        if let [page @ 0xB0..=0xB7] = *command {
            self.page = usize::from(page & 0x0F);
        }
        Ok(())
    }

    fn send_data(&mut self, data: &[u8]) -> Result<(), Self::Error> {
        let page = self.page;
        let is_needed =
            page == self.repair || !self.is_known[page] || !self.mirror.row_is(page, data);
        if is_needed {
            // If this fails, the display may have taken part of the row
            self.is_known[page] = false;
            self.display.send_data(data)?;
            self.is_known[page] = true;
        }
        if page == PAGES - 1 {
            self.repair = (self.repair + 1) % PAGES;
        }
        Ok(())
    }
}
