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

//! UT-WGH: the HX711 driver against scripted pins. WGH-03.

mod common;

use common::hx711::Chip;
use common::run;
use smartcoaster_core::weight::interface::AsyncStrainGaugeInterface;
use smartcoaster_core::weight::interface::hx711async::{Hx711Async, Hx711Gain};
use smartcoaster_test_macros::req;

/// Returns the reading and the number of clock pulses used.
fn read(value: i32, gain: Hx711Gain) -> (i32, usize) {
    let chip = Chip::new(value, 0);
    let (clock, data) = chip.lines();
    let mut driver = Hx711Async::new(clock, data, gain);
    let reading = run(async {
        driver.initialize().await.unwrap();
        driver.get_next_reading().await.unwrap()
    });
    (reading, chip.pulses.get())
}

#[test]
#[req("WGH-03")]
fn readings_are_24_bit_signed() {
    for (bits, expected) in [
        (0x000000, 0),
        (0x000001, 1),
        (0x123456, 0x123456),
        (0x7FFFFF, 8_388_607),
        (0x800000, -8_388_608),
        (0xFFFFFF, -1),
        (0xFFFF38, -200),
    ] {
        assert_eq!(read(bits, Hx711Gain::Gain128).0, expected, "{bits:#x}");
    }
}

#[test]
#[req("WGH-03")]
fn gain_sets_the_clock_count_and_not_the_value() {
    assert_eq!(read(0xABCDEF, Hx711Gain::Gain128), (-5_517_841, 25));
    assert_eq!(read(0xABCDEF, Hx711Gain::Gain32ChannelB), (-5_517_841, 26));
    assert_eq!(read(0xABCDEF, Hx711Gain::Gain64), (-5_517_841, 27));
}
