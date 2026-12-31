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

//! Screens as PNG files. The on-target test program uses this too.

use super::png::Image;
use smartcoaster_core::hmi::display_recorder::{HEIGHT, WIDTH};

const BLACK: [u8; 3] = [0, 0, 0];
const WHITE: [u8; 3] = [255, 255, 255];
const RED: [u8; 3] = [255, 60, 60];
const GREEN: [u8; 3] = [60, 220, 60];

pub fn to_png(screen: &[u8]) -> Vec<u8> {
    let image = Image {
        width: WIDTH,
        colours: &[BLACK, WHITE],
        pixels: screen.to_vec(),
    };
    image.to_png()
}

/// Reads an image that `to_png` wrote. Any other image gives nothing.
pub fn from_png(png: &[u8]) -> Option<Vec<u8>> {
    const PIXELS_AT: usize = 66;
    const ROW: usize = 1 + WIDTH / 8;
    let rows = png.get(PIXELS_AT..PIXELS_AT + HEIGHT * ROW)?;
    let screen: Vec<u8> = rows
        .chunks(ROW)
        .flat_map(|row| &row[1..])
        .flat_map(|byte| (0..8).rev().map(move |bit| byte >> bit & 1))
        .collect();
    (to_png(&screen) == png).then_some(screen)
}

/// Red pixels should be lit and are not. Green pixels are lit and should not be.
pub fn difference(expected: &[u8], actual: &[u8]) -> Image<'static> {
    Image {
        width: WIDTH,
        colours: &[BLACK, WHITE, RED, GREEN],
        pixels: expected
            .iter()
            .zip(actual)
            .map(|pair| match pair {
                (0, 0) => 0,
                (1, 1) => 1,
                (1, _) => 2,
                _ => 3,
            })
            .collect(),
    }
}
