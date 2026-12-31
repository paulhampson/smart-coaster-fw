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

use core::fmt;
use minicbor::{CborLen, Decode, Decoder, Encode, Encoder, decode, encode};

/// The longest suffix, such as `alpha` or `rc999`.
pub(crate) const MAX_SUFFIX: usize = 5;

/// The suffix of a version, filled up with zeros. A full release has none, and then the messages leave it out.
#[derive(PartialEq, Clone, Copy, Default)]
pub(crate) struct Suffix(pub(crate) [u8; MAX_SUFFIX]);

impl Suffix {
    const NONE: Self = Self([0; MAX_SUFFIX]);

    /// Reads what follows the `-` in `text`, which starts at `start`: `dev`, `alpha`, `beta`, or `rc1` to `rc999`.
    const fn from_text(text: &[u8], start: usize) -> Option<Self> {
        let length = text.len() - start;
        if length > MAX_SUFFIX {
            return None;
        }
        let mut suffix = [0; MAX_SUFFIX];
        let mut i = 0;
        while i < length {
            suffix[i] = text[start + i];
            i += 1;
        }

        let known = match &suffix {
            b"dev\0\0" | b"alpha" | b"beta\0" => true,
            [b'r', b'c', b'1'..=b'9', ..] => {
                let mut i = 3;
                while i < length && suffix[i].is_ascii_digit() {
                    i += 1;
                }
                i == length
            }
            _ => false,
        };
        if known { Some(Self(suffix)) } else { None }
    }

    fn as_str(&self) -> &str {
        let length = self.0.iter().position(|byte| *byte == 0);
        str::from_utf8(&self.0[..length.unwrap_or(MAX_SUFFIX)]).unwrap_or("")
    }
}

impl<C> Encode<C> for Suffix {
    fn encode<W: encode::Write>(
        &self,
        e: &mut Encoder<W>,
        _ctx: &mut C,
    ) -> Result<(), encode::Error<W::Error>> {
        e.str(self.as_str())?.ok()
    }

    fn is_nil(&self) -> bool {
        self.as_str().is_empty()
    }
}

impl<'b, C> Decode<'b, C> for Suffix {
    fn decode(d: &mut Decoder<'b>, _ctx: &mut C) -> Result<Self, decode::Error> {
        let text = d.str()?.as_bytes();
        let mut suffix = [0; MAX_SUFFIX];
        suffix
            .get_mut(..text.len())
            .ok_or_else(|| decode::Error::message("the version suffix is too long"))?
            .copy_from_slice(text);
        Ok(Self(suffix))
    }

    fn nil() -> Option<Self> {
        Some(Self::NONE)
    }
}

impl<C> CborLen<C> for Suffix {
    fn cbor_len(&self, ctx: &mut C) -> usize {
        self.as_str().cbor_len(ctx)
    }
}

#[derive(PartialEq, Clone, Copy, Default, Encode, Decode, CborLen)]
pub struct VersionNumber {
    #[n(0)]
    pub(crate) major: u16,
    #[n(1)]
    pub(crate) minor: u16,
    #[n(2)]
    pub(crate) patch: u16,
    /// Released bootloaders and host tools do not know this item, and skip it.
    #[n(3)]
    pub(crate) suffix: Suffix,
}

impl VersionNumber {
    pub const fn new(major: u16, minor: u16, patch: u16) -> Self {
        Self {
            major,
            minor,
            patch,
            suffix: Suffix::NONE,
        }
    }

    pub const fn major(&self) -> u16 {
        self.major
    }

    pub const fn minor(&self) -> u16 {
        self.minor
    }

    pub const fn patch(&self) -> u16 {
        self.patch
    }

    /// What follows the `-`, such as `dev` or `rc1`. Empty for a full release.
    pub fn suffix(&self) -> &str {
        self.suffix.as_str()
    }

    /// Reads a version such as `0.3.1` or `0.4.0-rc1`. The suffix can be `dev`, `alpha`, `beta`, or `rc1` to `rc999`.
    ///
    /// Gives `None` if the text is not such a version, or a number is over 65535.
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

        let mut version = Self::new(numbers[0], numbers[1], numbers[2]);
        if position < text.len() {
            if text[position] != b'-' {
                return None;
            }
            version.suffix = match Suffix::from_text(text, position + 1) {
                Some(suffix) => suffix,
                None => return None,
            };
        }
        Some(version)
    }
}

impl fmt::Display for VersionNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        match self.suffix() {
            "" => Ok(()),
            suffix => write!(f, "-{suffix}"),
        }
    }
}

/// Shows the suffix as text, for the logs.
impl fmt::Debug for VersionNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VersionNumber")
            .field("major", &self.major)
            .field("minor", &self.minor)
            .field("patch", &self.patch)
            .field("suffix", &self.suffix())
            .finish()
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
