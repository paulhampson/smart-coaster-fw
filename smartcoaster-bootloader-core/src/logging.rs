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

//! One set of log macros for both targets: `defmt` on the coaster, the `log` crate on a computer.

#[cfg(target_os = "none")]
pub(crate) use defmt::{Debug2Format, debug, error, info, trace, warn};

/// Stands in for `defmt::Debug2Format`. The `log` crate prints any `Debug` type without a wrapper.
#[cfg(not(target_os = "none"))]
pub(crate) use core::convert::identity as Debug2Format;
#[cfg(not(target_os = "none"))]
pub(crate) use log::{debug, error, info, trace, warn};
