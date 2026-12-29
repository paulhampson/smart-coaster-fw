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

use common::run;
use core::convert::Infallible;
use embedded_hal::digital::{ErrorType, InputPin, OutputPin};
use embedded_hal_async::digital::Wait;
use smartcoaster_core::weight::interface::AsyncStrainGaugeInterface;
use smartcoaster_core::weight::interface::hx711async::{Hx711Async, Hx711Gain};
use smartcoaster_test_macros::req;
use std::cell::Cell;
use std::rc::Rc;

/// The chip's side of the two wires. It puts out the next bit, highest first, on each rising clock edge. After 24 bits
/// the data line stays high.
struct Chip {
    value: u32,
    clocks: Cell<usize>,
}

struct Clock(Rc<Chip>);
struct Data(Rc<Chip>);

impl ErrorType for Clock {
    type Error = Infallible;
}

impl OutputPin for Clock {
    fn set_low(&mut self) -> Result<(), Infallible> {
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), Infallible> {
        self.0.clocks.set(self.0.clocks.get() + 1);
        Ok(())
    }
}

impl ErrorType for Data {
    type Error = Infallible;
}

impl InputPin for Data {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        Ok(match self.0.clocks.get() {
            0 => false, // conversion ready
            n @ 1..=24 => (self.0.value >> (24 - n)) & 1 == 1,
            _ => true,
        })
    }

    fn is_low(&mut self) -> Result<bool, Infallible> {
        self.is_high().map(|high| !high)
    }
}

impl Wait for Data {
    async fn wait_for_high(&mut self) -> Result<(), Infallible> {
        unimplemented!("not used by the driver")
    }

    async fn wait_for_low(&mut self) -> Result<(), Infallible> {
        assert!(self.is_low()?, "the script has no further conversions");
        Ok(())
    }

    async fn wait_for_rising_edge(&mut self) -> Result<(), Infallible> {
        unimplemented!("not used by the driver")
    }

    async fn wait_for_falling_edge(&mut self) -> Result<(), Infallible> {
        unimplemented!("not used by the driver")
    }

    async fn wait_for_any_edge(&mut self) -> Result<(), Infallible> {
        unimplemented!("not used by the driver")
    }
}

/// Returns the reading and the number of clock pulses used.
fn read(value: u32, gain: Hx711Gain) -> (i32, usize) {
    let chip = Rc::new(Chip {
        value,
        clocks: Cell::new(0),
    });
    let mut driver = Hx711Async::new(Clock(chip.clone()), Data(chip.clone()), gain);
    let reading = run(async {
        driver.initialize().await.unwrap();
        driver.get_next_reading().await.unwrap()
    });
    (reading, chip.clocks.get())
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
