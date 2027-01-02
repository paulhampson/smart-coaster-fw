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
use embassy_time::{Duration, Instant, MockDriver};
use embedded_hal::digital::{Error, ErrorKind, ErrorType, InputPin, OutputPin};
use embedded_hal_async::digital::Wait;
use std::cell::Cell;
use std::rc::Rc;

/// The chip has a new result this often, whether or not the last one was read.
pub const CONVERSION: Duration = Duration::from_millis(100);
/// While it replaces a result, the data line is high for this long. Measured on a coaster (DR-0071)
pub const UPDATE: Duration = Duration::from_micros(78);
/// How long a clock pulse of the driver takes on a coaster. The code around it takes most of that, which the mock clock
/// does not see.
const PULSE: Duration = Duration::from_micros(8);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    /// Using the data line gives an error. The pins of the RP2040 never do this
    PinError,
    /// The data line stays high, as when the chip is unplugged
    Silent,
    /// The data line stays low
    StuckLow,
}

/// It puts out the next bit, highest first, on each rising clock edge. After 24 bits the data line stays high until the
/// next result is ready. A new result replaces the old one also in the middle of a reading, which then starts again from
/// the highest bit.
pub struct Chip {
    /// The value measured. Only the low 24 bits are sent
    pub load: Cell<i32>,
    /// Added to one reading and taken from the next
    pub noise: Cell<i32>,
    pub fault: Cell<Option<Fault>>,
    /// Clock pulses since it was made
    pub pulses: Cell<usize>,
    /// Holds up the processor after this many pulses, for this long
    pub hold_up: Cell<Option<(usize, Duration)>>,
    /// Bits being sent, and how many have been
    reading: Cell<i32>,
    sent: Cell<usize>,
    /// The number of the result that is in place. There is none yet at 0
    result: Cell<u64>,
    started: Instant,
}

impl Chip {
    pub fn new(load: i32, noise: i32) -> Rc<Self> {
        Rc::new(Self {
            load: Cell::new(load),
            noise: Cell::new(noise),
            fault: Cell::default(),
            pulses: Cell::default(),
            hold_up: Cell::default(),
            reading: Cell::default(),
            sent: Cell::new(0),
            result: Cell::new(0),
            started: Instant::now(),
        })
    }

    /// The two lines to the driver
    pub fn lines(self: &Rc<Self>) -> (Clock, Data) {
        (Clock(self.clone()), Data(self.clone()))
    }

    /// The number of the result that is in place at this time
    fn latest_result(&self) -> u64 {
        self.started.elapsed().as_ticks() / CONVERSION.as_ticks()
    }

    /// Puts a new result in place when it is time. Gives whether there is one, and it is not being replaced.
    fn is_ready(&self) -> bool {
        let time = self.started.elapsed().as_ticks();
        let result = self.latest_result();
        if self.result.replace(result) != result {
            self.sent.set(0);
        }
        let until_next = CONVERSION.as_ticks() - time % CONVERSION.as_ticks();
        result > 0 && until_next > UPDATE.as_ticks()
    }

    fn is_high(&self) -> Result<bool, PinError> {
        match self.fault.get() {
            Some(Fault::PinError) => return Err(PinError),
            Some(Fault::Silent) => return Ok(true),
            Some(Fault::StuckLow) => return Ok(false),
            None => {}
        }
        if !self.is_ready() {
            return Ok(true);
        }
        Ok(match self.sent.get() {
            0 => false,
            n @ 1..=24 => (self.reading.get() >> (24 - n)) & 1 == 1,
            _ => true,
        })
    }

    fn clock(&self) {
        self.pulses.set(self.pulses.get() + 1);
        if !self.is_ready() {
            return;
        }
        if self.sent.get() == 0 {
            self.reading.set(self.load.get() + self.noise.get());
            self.noise.set(-self.noise.get());
        }
        self.sent.set(self.sent.get() + 1);
    }

    /// Waits until the line has become low, or is low already if that is enough. Like the RP2040, it also notices that the
    /// line fell while the processor was held up.
    async fn until_low(&self, must_fall: bool) -> Result<(), PinError> {
        let mut was_high = !must_fall;
        let mut last_result = self.latest_result();
        poll_fn(|_| {
            let is_high = match self.is_high() {
                Ok(is_high) => is_high,
                Err(error) => return Poll::Ready(Err(error)),
            };
            if self.fault.get().is_some() {
                // The line does not show the results
                last_result = self.latest_result();
            }
            if was_high && !is_high || self.latest_result() != last_result {
                return Poll::Ready(Ok(()));
            }
            was_high |= is_high;
            Poll::Pending
        })
        .await
    }
}

/// Time passes, and nothing else runs, as while flash is erased.
pub fn hold_up_processor(time: Duration) {
    MockDriver::get().advance(time);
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
        if let Some((pulses, time)) = self.0.hold_up.get()
            && pulses == self.0.pulses.get()
        {
            self.0.hold_up.set(None);
            hold_up_processor(time);
        }
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), PinError> {
        self.0.clock();
        hold_up_processor(PULSE);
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
        self.0.until_low(false).await
    }

    async fn wait_for_high(&mut self) -> Result<(), PinError> {
        unimplemented!("not used by the driver")
    }

    async fn wait_for_rising_edge(&mut self) -> Result<(), PinError> {
        unimplemented!("not used by the driver")
    }

    async fn wait_for_falling_edge(&mut self) -> Result<(), PinError> {
        self.0.until_low(true).await
    }

    async fn wait_for_any_edge(&mut self) -> Result<(), PinError> {
        unimplemented!("not used by the driver")
    }
}
