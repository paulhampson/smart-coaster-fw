#![no_std]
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

//! Application code that does not depend on the RP2040. It builds for the coaster and for a computer, so that it can be
//! tested without hardware.

// Our traits are used only by our own tasks, which need no `Send` bound on the futures
#![allow(async_fn_in_trait)]

// Call `micromath` functions as `F32Ext::round(x)`, not `x.round()`. In tests, `x.round()` picks the standard library's
// version instead, so the tests would not check the calculation that the coaster does.

mod logging;

pub mod application;
pub mod drink_monitor;
pub mod hmi;
pub mod led;
pub mod rtc;
pub mod storage;
#[cfg(feature = "test-cli")]
pub mod test_cli;
pub mod weight;
