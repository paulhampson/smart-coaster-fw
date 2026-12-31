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

pub mod builder;
pub mod chunk;
pub mod ready_to_download;

pub const CHUNK_SIZE: usize = 256;

/// The largest image that fits in the application's flash, in bytes. The size of the active partition in
/// `memory_common.x`, which has been the same in every release.
pub const MAX_IMAGE_SIZE: usize = 2 * 1024 * 1024;
