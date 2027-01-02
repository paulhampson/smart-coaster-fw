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

//! Reads the copy of the screen in the coaster's memory. `DisplayMirror` in `smartcoaster-core` describes it.

use crate::device::Screen;
use smartcoaster_core::hmi::display_recorder::{HEIGHT, WIDTH};
use smartcoaster_sim::screen_from_memory;

/// A counter, then on or off, contrast and the pixels
pub const WORDS: usize = 258;
const ON: usize = 4;
const PIXELS: usize = 6;
/// Any odd number means that a frame is only partly written
pub const PARTLY_WRITTEN: u32 = 1;

/// The number of a whole frame. It is 0 until the first one.
pub fn frame(counter: u32) -> Option<u32> {
    (counter != 0 && counter.is_multiple_of(2)).then_some(counter)
}

/// `counter_after` is the counter, read again after the words. Gives nothing if there is no whole frame.
pub fn screen(words: &[u32; WORDS], counter_after: u32) -> Option<Screen> {
    if frame(words[0])? != counter_after {
        return None;
    }
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    Some(Screen {
        pixels: screen_from_memory(&bytes[PIXELS..][..WIDTH * HEIGHT / 8]),
        is_on: bytes[ON] != 0,
    })
}
