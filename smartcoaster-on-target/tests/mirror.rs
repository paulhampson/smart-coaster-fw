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

//! The copy of the screen in the coaster's memory is read as `DisplayMirror` lays it out.

use smartcoaster_on_target::mirror::{PARTLY_WRITTEN, WORDS, screen};

const COUNTER: u32 = 2;

/// On or off at byte 4, contrast at 5, and pixels from 6.
fn memory(on: u8) -> [u32; WORDS] {
    let mut words = [0; WORDS];
    words[0] = COUNTER;
    // The top left pixel is lit
    words[1] = u32::from_le_bytes([on, 0x80, 0x01, 0]);
    words
}

#[test]
fn the_pixels_and_whether_the_display_is_on_are_read() {
    for (on, is_on) in [(1, true), (0, false)] {
        let screen = screen(&memory(on), COUNTER).unwrap();
        assert_eq!(screen.is_on, is_on);
        assert_eq!(screen.pixels[0], 1);
        assert_eq!(screen.pixels.iter().filter(|lit| **lit == 1).count(), 1);
    }
}

#[test]
fn a_frame_that_is_missing_or_only_partly_written_is_not_a_screen() {
    let mut words = memory(1);
    assert!(screen(&words, COUNTER + 2).is_none());
    for counter in [0, PARTLY_WRITTEN] {
        words[0] = counter;
        assert!(screen(&words, counter).is_none());
    }
}
