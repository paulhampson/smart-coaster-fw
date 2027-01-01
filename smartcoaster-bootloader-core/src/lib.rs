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

//! The parts of the bootloader that need no RP2040 types: the button check at power-on, and receiving new firmware. They
//! are here so that they can be tested on a computer.

#![no_std]

pub mod button_check;
mod cbor_send_receive;
pub mod firmware_download;
mod logging;
pub mod start_mode;
