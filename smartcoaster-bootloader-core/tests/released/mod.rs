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
//! The update protocol of release v2026.1.0: its messages, host session and download loop. Coasters and tools in use still
//! have this code, so do not correct or update it.
//!
//! It is a copy. Only the imports, the USB types, the display, the logging and the formatting were changed.

// It is kept as it was released
#![allow(clippy::all, dead_code, unused_imports)]

mod cbor_send_receive;
pub mod download_loop;
pub mod host_session;
pub mod messages;
mod util;
