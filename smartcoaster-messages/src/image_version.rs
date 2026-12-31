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

//! The version that an application image holds, so that the host tools can send it to the bootloader.
//!
//! Tools in use look for it at a fixed place, so its place and layout must not change.

use crate::custom_data_types::VersionNumber;

/// Where the block starts in an image: directly after the RP2040's vector table.
const OFFSET: usize = 192;

/// Shows that a version follows.
const MARKER: &[u8; 16] = b"SmartCoaster ver";

pub const BLOCK_SIZE: usize = 24;

/// The block for the application to hold: the marker, the three numbers with their lowest byte first, and two zeros.
pub const fn block(version: VersionNumber) -> [u8; BLOCK_SIZE] {
    let mut block = [0; BLOCK_SIZE];
    let mut i = 0;
    while i < MARKER.len() {
        block[i] = MARKER[i];
        i += 1;
    }
    let numbers = [version.major, version.minor, version.patch];
    let mut i = 0;
    while i < numbers.len() {
        let [low, high] = numbers[i].to_le_bytes();
        block[MARKER.len() + i * 2] = low;
        block[MARKER.len() + i * 2 + 1] = high;
        i += 1;
    }
    block
}

/// The version that `image` holds, or `None` if it does not hold one.
pub fn find(image: &[u8]) -> Option<VersionNumber> {
    let block = image.get(OFFSET..OFFSET + BLOCK_SIZE)?;
    let numbers = block.strip_prefix(MARKER)?;
    let number = |index: usize| u16::from_le_bytes([numbers[index * 2], numbers[index * 2 + 1]]);
    Some(VersionNumber::new(number(0), number(1), number(2)))
}
