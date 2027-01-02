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

//! The settings and drinks of an older coaster are found after the real code has moved them, and a missing one is noticed.

mod common;

use common::stored::{Stored, updated};
use smartcoaster_core::storage::layout;
use smartcoaster_on_target::stored::{PARTS, before_the_update, problem};

#[test]
fn the_data_goes_where_old_firmware_has_it() {
    let (address, data) = before_the_update();
    assert_eq!((address, data.len()), (0x10FF_6000, 0xA000));
    let sizes = PARTS.map(|(address, size)| (address, size));
    assert_eq!(sizes, [(0x10DF_6000, 0x2000), (0x10FF_6000, 0xA000)]);
    assert_eq!(layout::PARTITION.end, 0x0100_0000);
}

#[test]
fn nothing_is_missing_after_the_update() {
    assert_eq!(problem(&updated(Stored::Everything)), None);
}

#[test]
fn drinks_that_were_not_moved_are_missing() {
    let problem = problem(&updated(Stored::NotMoved)).unwrap();
    assert_eq!(problem, "drink 1 of 20 is not in the history");
}

#[test]
fn a_lost_drink_and_a_lost_setting_are_named() {
    let drink = problem(&updated(Stored::WithoutLastDrink)).unwrap();
    assert_eq!(drink, "drink 20 of 20 is not in the history");
    let setting = problem(&updated(Stored::WithoutSettings)).unwrap();
    assert_eq!(setting, "setting 1 is Ok(None), not Float(1e-7)");
}
