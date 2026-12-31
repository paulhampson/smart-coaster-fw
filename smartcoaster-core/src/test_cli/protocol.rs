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

//! How requests and replies are written.

use core::fmt::{Arguments, Write};
use crc::{CRC_16_IBM_3740, Crc};
use heapless::String;

pub const MAX_REQUEST: usize = 128;
pub const MAX_REPLY: usize = 160;

const CHECKSUM: Crc<u16> = Crc::<u16>::new(&CRC_16_IBM_3740);

/// Where replies go. Bytes may be lost, but not changed or reordered.
pub trait Connection {
    async fn send(&mut self, bytes: &[u8]);
}

/// The end of a reply line: a space, a star and the checksum of everything before them.
const CHECKSUM_LENGTH: usize = 6;

/// One line of a reply, ready to send.
pub(super) fn reply_line(sequence: u32, text: Arguments) -> String<MAX_REPLY> {
    let mut line = String::new();
    // Text that is too long is cut off, and leaves room for the checksum and the line end
    let mut text_part = String::<{ MAX_REPLY - CHECKSUM_LENGTH - 1 }>::new();
    let _ = write!(text_part, "{sequence} ").and_then(|()| text_part.write_fmt(text));
    let checksum = CHECKSUM.checksum(text_part.as_bytes());
    let _ = writeln!(line, "{text_part} *{checksum:04X}");
    line
}

/// Splits a request into its sequence number and command.
pub(super) fn parse_request(line: &str) -> Option<(u32, &str)> {
    let (sequence, command) = line.trim().split_once(' ')?;
    Some((sequence.parse().ok()?, command.trim()))
}

pub fn format_request(sequence: u32, command: &str) -> String<MAX_REQUEST> {
    let mut line = String::new();
    writeln!(line, "{sequence} {command}").expect("the request is too long");
    line
}

/// One line of a reply, as the host reads it.
#[derive(Debug, PartialEq)]
pub enum Reply<'a> {
    Data(&'a str),
    Done,
    Failed(&'a str),
}

/// Gives nothing if the line is damaged.
pub fn parse_reply(line: &str) -> Option<(u32, Reply<'_>)> {
    let (text, checksum) = line.trim_end().rsplit_once(" *")?;
    if u16::from_str_radix(checksum, 16) != Ok(CHECKSUM.checksum(text.as_bytes())) {
        return None;
    }
    let (sequence, text) = text.split_once(' ')?;
    let reply = match text.split_once(' ') {
        None if text == "ok" => Reply::Done,
        Some((":", data)) => Reply::Data(data),
        Some(("err", reason)) => Reply::Failed(reason),
        _ => return None,
    };
    Some((sequence.parse().ok()?, reply))
}

/// Puts the bytes that arrive together into requests.
#[derive(Default)]
pub struct RequestReader {
    /// Has room for one more than a request may have, so that one that is too long is refused
    line: heapless::Vec<u8, { MAX_REQUEST + 1 }>,
    complete: bool,
}

impl RequestReader {
    /// Forgets a request that is not complete.
    pub fn clear(&mut self) {
        self.line.clear();
        self.complete = false;
    }

    /// Takes the next byte. Gives the request if this was the last byte of one.
    pub fn push(&mut self, byte: u8) -> Option<&str> {
        if core::mem::take(&mut self.complete) {
            self.line.clear();
        }
        if byte == b'\n' {
            self.complete = true;
            return core::str::from_utf8(&self.line).ok();
        }
        if self.line.push(byte).is_err()
            && let Some(last) = self.line.last_mut()
        {
            // Not a space, which would be left off and make the request look short enough
            *last = b'~';
        }
        None
    }
}
