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

use minicbor::{CborLen, Decode, Encode};

#[derive(Debug, PartialEq, Clone, Copy, Default, Encode, Decode, CborLen)]
pub struct VersionNumber {
    #[n(0)]
    pub(crate) major: u16,
    #[n(1)]
    pub(crate) minor: u16,
    #[n(2)]
    pub(crate) patch: u16,
}

impl VersionNumber {
    pub const fn new(major: u16, minor: u16, patch: u16) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// Reads a version such as `0.3.1`. A suffix that starts with `-` or `+` is left out.
    ///
    /// Gives `None` if the text is not a version, or a number is over 65535.
    pub const fn from_text(text: &str) -> Option<Self> {
        let text = text.as_bytes();
        let mut numbers = [0u16; 3];
        let mut position = 0;

        let mut index = 0;
        while index < numbers.len() {
            if index > 0 {
                if position >= text.len() || text[position] != b'.' {
                    return None;
                }
                position += 1;
            }

            let start = position;
            let mut number = 0u32;
            while position < text.len() && text[position].is_ascii_digit() {
                number = number * 10 + (text[position] - b'0') as u32;
                if number > u16::MAX as u32 {
                    return None;
                }
                position += 1;
            }
            if position == start {
                return None;
            }
            numbers[index] = number as u16;
            index += 1;
        }

        if position < text.len() && !matches!(text[position], b'-' | b'+') {
            return None;
        }
        Some(Self::new(numbers[0], numbers[1], numbers[2]))
    }
}

#[derive(Debug, PartialEq, Default, Decode, Encode, CborLen)]
pub struct AsconHash256Bytes {
    #[n(0)]
    hash: [u8; 32],
}

impl AsconHash256Bytes {
    pub fn from_bytes(hash_bytes: [u8; 32]) -> Self {
        Self { hash: hash_bytes }
    }
}
