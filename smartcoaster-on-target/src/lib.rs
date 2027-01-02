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

//! Tests on a real coaster. Section 6.1 of the verification plan describes this program.
//!
//! The tests and the runner work with any [`device::Device`], so they can be tried on the simulated coaster too.

pub mod bootloader_screen;
pub mod clock;
pub mod coaster;
pub mod device;
mod diagnostics;
pub mod evidence;
pub mod figures;
mod history;
mod in_use;
mod input;
mod layouts;
pub mod led_patterns;
mod leds;
pub mod limits;
pub mod log_memory;
pub mod log_reader;
mod menu;
pub mod mirror;
pub mod options;
pub mod real;
pub mod records;
pub mod reference;
pub mod release;
pub mod runner;
pub mod scale;
pub mod screen;
pub mod screen_text;
mod settings;
pub mod simulated;
pub mod suite;
mod weighing;

#[path = "../../smartcoaster-core/tests/common/png.rs"]
mod png;
#[path = "../../smartcoaster-core/tests/common/screen_png.rs"]
mod screen_png;
