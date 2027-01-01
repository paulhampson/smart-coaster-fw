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

//! The bootloader's screen is found in its memory, wherever it is there.

use smartcoaster_on_target::bootloader_screen::closest;

const SIZE: usize = 1024;

/// A screen with one lit pixel, in the layout of the display and as a list of pixels.
fn one_pixel(x: usize, y: usize) -> (Vec<u8>, Vec<u8>) {
    let (mut bytes, mut pixels) = (vec![0; SIZE], vec![0; 128 * 64]);
    bytes[y / 8 * 128 + x] = 1 << (y % 8);
    pixels[y * 128 + x] = 1;
    (bytes, pixels)
}

#[test]
fn a_screen_is_found_at_any_place() {
    let (bytes, pixels) = one_pixel(5, 13);
    for before in [0, 1, 65, 136] {
        let memory = [vec![0xA5; before], bytes.clone(), vec![0x5A; 136 - before]].concat();
        assert_eq!(
            closest(&memory, &pixels),
            Some((0, pixels.clone())),
            "{before}"
        );
    }
}

#[test]
fn another_screen_gives_the_number_of_different_pixels() {
    let (bytes, pixels) = one_pixel(5, 13);
    let (_, wanted) = one_pixel(6, 13);
    let memory = [vec![0xFF; 65], bytes, vec![0xFF; 71]].concat();
    assert_eq!(closest(&memory, &wanted), Some((2, pixels)));
}

#[test]
fn too_little_memory_has_no_screen() {
    let (_, wanted) = one_pixel(0, 0);
    assert_eq!(closest(&[0; SIZE - 1], &wanted), None);
}
