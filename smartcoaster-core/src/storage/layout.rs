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

//! Where the application keeps its data in flash. `memory_common.x` has the same sizes.

use core::ops::Range;

/// An area from its start in the partition, and the size of it.
const fn area(start: u32, size: u32) -> Range<u32> {
    start..start + size
}

const FLASH_END: u32 = 16 * 1024 * 1024;

const ERROR_LOG_SIZE: u32 = 0x4000;
const CONSUMPTION_LOG_SIZE: u32 = 0x20_0000;
const FORMER_LOG_SIZE: u32 = 0x8000;
const SETTINGS_SIZE: u32 = 0x2000;

/// From the start of flash. The other areas are parts of it, and count from its start.
///
/// It ends where flash ends. Coasters in use have data in it, so a new area goes in front of the others.
pub const PARTITION: Range<u32> = FLASH_END - SETTINGS.end..FLASH_END;
pub const ERROR_LOG: Range<u32> = area(0, ERROR_LOG_SIZE);
pub const CONSUMPTION_LOG: Range<u32> = area(ERROR_LOG.end, CONSUMPTION_LOG_SIZE);
/// The consumption log of firmware up to v2026.1.0. The settings after it cannot move, because older firmware uses them
/// too.
pub const FORMER_CONSUMPTION_LOG: Range<u32> = area(CONSUMPTION_LOG.end, FORMER_LOG_SIZE);
pub const SETTINGS: Range<u32> = area(FORMER_CONSUMPTION_LOG.end, SETTINGS_SIZE);
