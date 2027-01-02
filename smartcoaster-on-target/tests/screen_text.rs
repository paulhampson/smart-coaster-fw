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

//! Text is read from the same images that CI compares the screens with.

use smartcoaster_on_target::reference::Reference;
use smartcoaster_on_target::screen_text::read_row;

macro_rules! screen {
    ($path:literal) => {
        Reference {
            name: $path,
            png: include_bytes!(concat!("../../smartcoaster-core/tests/golden/", $path)),
            rows: Reference::WHOLE,
        }
        .screen()
    };
}

#[test]
fn the_about_screen_is_read() {
    let screen = screen!("settings/about.png");
    let rows = [1, 11, 21, 31, 41, 51].map(|y| read_row(&screen, y, 20));
    let expected = [
        "Pkg: 2026.2.0",
        "App: 1.2.3",
        "Boot: 0.5.0",
        "Commit: abc1234",
        "Tag: v2026.2.0",
        "License: GPL-3.0",
    ];
    assert_eq!(rows, expected.map(|text| Some(text.into())));
}

#[test]
fn the_heap_screen_and_the_clock_in_test_mode_are_read() {
    let screen = screen!("settings/heap-status.png");
    let rows = [0, 16, 32, 42].map(|y| read_row(&screen, y, 21));
    let expected = [
        "Used: 1532 bytes",
        "Free: 14852 bytes",
        "Press button to",
        "return to menu",
    ];
    assert_eq!(rows, expected.map(|text| Some(text.into())));

    let screen = screen!("settings/test-mode-used.png");
    let row = read_row(&screen, 40, 21);
    assert_eq!(row.as_deref(), Some("2026-03-14 14:25:36"));
}

#[test]
fn an_empty_row_is_empty_text() {
    assert_eq!(read_row(&[0; 128 * 64], 54, 21).as_deref(), Some(""));
}

#[test]
fn what_is_not_plain_text_is_refused() {
    let screen = screen!("settings/heap-status.png");
    // A pixel too many or too few, in the first character
    for pixel in 0..6 {
        let mut damaged = screen.clone();
        damaged[3 * 128 + pixel] ^= 1;
        assert_eq!(read_row(&damaged, 0, 21), None, "pixel {pixel}");
    }
    let inverted: Vec<u8> = screen.iter().map(|lit| 1 - lit).collect();
    assert_eq!(read_row(&inverted, 0, 21), None);
    // Between two rows of text
    assert_eq!(read_row(&screen, 4, 21), None);
}
