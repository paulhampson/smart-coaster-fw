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

//! Finds the bootloader's screen in its memory.
//!
//! The bootloader has no `DISPLAY_MIRROR`, because it must not change for a test. But its display driver keeps the
//! picture in the data of the display task, with the same layout.

use smartcoaster_core::hmi::display_recorder::{HEIGHT, WIDTH};
use smartcoaster_sim::screen_from_memory;

/// Part of the name that the compiler gives to the data of the display task
pub const TASK_DATA: &str = "display_task4POOL";
const BYTES: usize = WIDTH * HEIGHT / 8;

/// The part of `memory` that is most like the screen, and how many pixels are different. Gives nothing if `memory` is
/// too small for a screen.
pub fn closest(memory: &[u8], wanted: &[u8]) -> Option<(usize, Vec<u8>)> {
    let screens = memory.windows(BYTES).map(|bytes| {
        let pixels = screen_from_memory(bytes);
        let count = pixels.iter().zip(wanted).filter(|(a, e)| a != e).count();
        (count, pixels)
    });
    screens.min_by_key(|(count, _)| *count)
}
