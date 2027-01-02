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

//! The reference images, which CI compares with the screens too.

use crate::screen_png::from_png;
use smartcoaster_core::hmi::display_recorder::HEIGHT;
use std::ops::Range;

/// A screen that a test waits for.
#[derive(Clone)]
pub struct Reference {
    pub name: &'static str,
    pub png: &'static [u8],
    /// The rows that are compared. Others have something in them that changes by itself, such as the time
    pub rows: Range<usize>,
}

impl Reference {
    pub const WHOLE: Range<usize> = 0..HEIGHT;
    /// Without the bar with the date and time
    pub const BELOW_STATUS_BAR: Range<usize> = 10..HEIGHT;

    /// 1 for each lit pixel, from left to right, then down.
    pub fn screen(&self) -> Vec<u8> {
        from_png(self.png).unwrap_or_else(|| panic!("the image of {} is damaged", self.name))
    }
}

/// One of the images in `smartcoaster-core/tests/golden`. The whole screen is compared, unless rows are given.
macro_rules! reference {
    ($folder:literal, $name:expr) => {
        $crate::reference::reference!($folder, $name, $crate::reference::Reference::WHOLE)
    };
    ($folder:literal, $name:expr, $rows:expr) => {
        $crate::reference::Reference {
            name: $name,
            png: include_bytes!(concat!(
                "../../smartcoaster-core/tests/golden/",
                $folder,
                "/",
                $name,
                ".png"
            )),
            rows: $rows,
        }
    };
}
pub(crate) use reference;
