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

//! The version that a firmware image holds. The host tools send the application's version to the bootloader, and the
//! application shows that of the bootloader.
//!
//! Tools and applications in use look for it at a fixed place, so its place and layout must not change.

use crate::custom_data_types::{MAX_SUFFIX, Suffix, VersionNumber};

/// The size of the RP2040's vector table. The block is directly after it.
const VECTOR_TABLE_SIZE: usize = 192;

/// The second-stage boot code, which is in front of the bootloader in flash and in its `.bin` file.
const BOOT2_SIZE: usize = 256;

/// Shows that a version follows.
const MARKER: &[u8; 16] = b"SmartCoaster ver";

const SUFFIX_OFFSET: usize = MARKER.len() + 6;

pub const BLOCK_SIZE: usize = 28;

/// How much of the start of flash `find_bootloader` needs.
pub const BOOTLOADER_READ_SIZE: usize = BOOT2_SIZE + VECTOR_TABLE_SIZE + BLOCK_SIZE;

/// The block for an image to hold: the marker, the three numbers with their lowest byte first, the suffix filled up with
/// zeros, and a zero.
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
    let mut i = 0;
    while i < MAX_SUFFIX {
        block[SUFFIX_OFFSET + i] = version.suffix.0[i];
        i += 1;
    }
    block
}

/// The version that an application image holds, or `None` if it does not hold one.
pub fn find(image: &[u8]) -> Option<VersionNumber> {
    find_at(image, VECTOR_TABLE_SIZE)
}

/// The version of the bootloader, from the start of flash or of its `.bin` file. `None` if it does not hold one, as in
/// bootloaders up to release v2026.1.0.
pub fn find_bootloader(flash: &[u8]) -> Option<VersionNumber> {
    find_at(flash, BOOT2_SIZE + VECTOR_TABLE_SIZE)
}

fn find_at(data: &[u8], offset: usize) -> Option<VersionNumber> {
    let block = data.get(offset..offset + BLOCK_SIZE)?;
    let numbers = block.strip_prefix(MARKER)?;
    let number = |index: usize| u16::from_le_bytes([numbers[index * 2], numbers[index * 2 + 1]]);
    let mut version = VersionNumber::new(number(0), number(1), number(2));
    version.suffix = Suffix(block[SUFFIX_OFFSET..][..MAX_SUFFIX].try_into().ok()?);
    Some(version)
}
