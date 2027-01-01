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

//! A coaster in update mode, simulated on a computer.
//!
//! The download loop, the firmware updater and the swap at start-up are the real ones. Only the flash and the USB
//! connection are stand-ins.

mod coaster;
mod connection;

pub use coaster::{ACTIVE_SIZE, Coaster, DFU_SIZE, RamFlash, STATE_WRITE_SIZE};
pub use connection::{Outcome, WrongHash};
