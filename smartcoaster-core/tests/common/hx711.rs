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

//! A fake HX711 chip: a clock line in, and a data line out.

use core::future::poll_fn;
use core::task::Poll;
use embassy_time::{Duration, Instant};
use embedded_hal::digital::{Error, ErrorKind, ErrorType, InputPin, OutputPin};
use embedded_hal_async::digital::Wait;
use std::cell::Cell;
use std::rc::Rc;

/// The time a conversion takes on the coaster
const CONVERSION: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    /// Using the data line gives an error. The pins of the RP2040 never do this
    PinError,
    /// The data line stays high, as when the chip is unplugged
    Silent,
}

/// It puts out the next bit, highest first, on each rising clock edge. After 24 bits the data line stays high until the
/// next conversion is ready.
pub struct Chip {
    /// The value measured. Only the low 24 bits are sent
    pub load: Cell<i32>,
    /// Added to one reading and taken from the next
    pub noise: Cell<i32>,
    pub fault: Cell<Option<Fault>>,
    /// Clock pulses since it was made
    pub pulses: Cell<usize>,
    /// Bits being sent, and how many have been
    reading: Cell<i32>,
    sent: Cell<usize>,
    ready_at: Cell<Instant>,
}

impl Chip {
    pub fn new(load: i32, noise: i32) -> Rc<Self> {
        Rc::new(Self {
            load: Cell::new(load),
            noise: Cell::new(noise),
            fault: Cell::default(),
            pulses: Cell::default(),
            reading: Cell::default(),
            sent: Cell::new(0),
            ready_at: Cell::new(Instant::now() + CONVERSION),
        })
    }

    /// The two lines to the driver
    pub fn lines(self: &Rc<Self>) -> (Clock, Data) {
        (Clock(self.clone()), Data(self.clone()))
    }

    fn is_high(&self) -> Result<bool, PinError> {
        match self.fault.get() {
            Some(Fault::PinError) => return Err(PinError),
            Some(Fault::Silent) => return Ok(true),
            None => {}
        }
        let ready = Instant::now() >= self.ready_at.get();
        if self.sent.get() >= 24 && ready {
            self.sent.set(0);
        }
        Ok(match self.sent.get() {
            0 => !ready,
            n @ 1..=24 => (self.reading.get() >> (24 - n)) & 1 == 1,
            _ => true,
        })
    }

    fn clock(&self) {
        if self.sent.get() == 0 {
            let now = Instant::now();
            assert!(now >= self.ready_at.get(), "read before it was ready");
            self.ready_at.set(now + CONVERSION);
            self.reading.set(self.load.get() + self.noise.get());
            self.noise.set(-self.noise.get());
        }
        self.sent.set(self.sent.get() + 1);
        self.pulses.set(self.pulses.get() + 1);
    }
}

#[derive(Debug)]
pub struct PinError;

impl Error for PinError {
    fn kind(&self) -> ErrorKind {
        ErrorKind::Other
    }
}

pub struct Clock(Rc<Chip>);
pub struct Data(Rc<Chip>);

impl ErrorType for Clock {
    type Error = PinError;
}

impl OutputPin for Clock {
    fn set_low(&mut self) -> Result<(), PinError> {
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), PinError> {
        self.0.clock();
        Ok(())
    }
}

impl ErrorType for Data {
    type Error = PinError;
}

impl InputPin for Data {
    fn is_high(&mut self) -> Result<bool, PinError> {
        self.0.is_high()
    }

    fn is_low(&mut self) -> Result<bool, PinError> {
        self.0.is_high().map(|high| !high)
    }
}

impl Wait for Data {
    async fn wait_for_low(&mut self) -> Result<(), PinError> {
        poll_fn(|_| match self.0.is_high() {
            Ok(true) => Poll::Pending,
            Ok(false) => Poll::Ready(Ok(())),
            Err(error) => Poll::Ready(Err(error)),
        })
        .await
    }

    async fn wait_for_high(&mut self) -> Result<(), PinError> {
        unimplemented!("not used by the driver")
    }

    async fn wait_for_rising_edge(&mut self) -> Result<(), PinError> {
        unimplemented!("not used by the driver")
    }

    async fn wait_for_falling_edge(&mut self) -> Result<(), PinError> {
        unimplemented!("not used by the driver")
    }

    async fn wait_for_any_edge(&mut self) -> Result<(), PinError> {
        unimplemented!("not used by the driver")
    }
}
