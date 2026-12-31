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

//! The schema number of the update protocol, which the bootloader and the host tools tell each other.
//!
//! Section 8.4 of the architecture lists what each number added. "Change the update protocol" there says when it goes up.

/// The protocol that this code uses.
pub const PROTOCOL_SCHEMA: u16 = 2;

/// The protocol of releases v0.3.0 to v2026.1.0, which do not send a number.
pub const RELEASED_PROTOCOL_SCHEMA: u16 = 1;

/// The protocol that the sender of a message uses. `received` is the number in the message.
pub fn schema_of(received: Option<u16>) -> u16 {
    received.unwrap_or(RELEASED_PROTOCOL_SCHEMA)
}
