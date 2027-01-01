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

//! Keeps a display that does not answer from stopping the coaster.
//!
//! A reset of the RP2040 does not reset the display. If it comes in the middle of a transfer, the display can hold the I2C
//! data line low, and then no transfer can start. The I2C driver would wait for that with no time limit.

use core::convert::Infallible;
use core::pin::pin;
use core::task::{Context, Poll, Waker};
use embassy_time::{Duration, Instant};
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal_02::blocking::i2c::Write;
use embedded_hal_async::i2c::I2c;

/// The speed of the display's I2C bus, the most that the SH1106 allows.
pub const BUS_FREQUENCY_HZ: u32 = 400_000;

/// How long a write may take. The longest write, one row of the screen, takes about 4 ms.
pub const WRITE_LIMIT: Duration = Duration::from_millis(50);

/// Half a clock pulse at 50 kHz, which is slower than the display needs.
const HALF_PULSE_US: u32 = 10;

/// A device lets go of the data line after at most this many: the bits of a byte, and its acknowledge.
const MAX_PULSES: usize = 9;

/// What was found, and done, on the data line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DataLine {
    /// It was not held.
    Free,
    /// It was held, and has been let go.
    Freed,
    /// It is still held, or the clock line is.
    Held,
}

/// Makes the display let go of the data line, if it holds it. Call this before the I2C driver takes the pins.
///
/// Both pins are open-drain with a pull-up, and let go. They are let go again when this returns.
pub fn free_data_line<P>(sda: &mut P, scl: &mut P, delay: &mut impl DelayNs) -> DataLine
where
    P: InputPin<Error = Infallible> + OutputPin,
{
    // Time for the pull-ups to raise the lines
    delay.delay_us(HALF_PULSE_US);
    let Ok(clock_held) = scl.is_low();
    if clock_held {
        return DataLine::Held;
    }
    let Ok(data_free) = sda.is_high();
    if data_free {
        return DataLine::Free;
    }

    for _ in 0..MAX_PULSES {
        let Ok(()) = scl.set_low();
        delay.delay_us(HALF_PULSE_US);
        let Ok(let_go) = sda.is_high();
        if let_go {
            // A stop condition: the data line rises while the clock line is high
            let Ok(()) = sda.set_low();
            delay.delay_us(HALF_PULSE_US);
            let Ok(()) = scl.set_high();
            delay.delay_us(HALF_PULSE_US);
            let Ok(()) = sda.set_high();
            delay.delay_us(HALF_PULSE_US);
            return DataLine::Freed;
        }
        let Ok(()) = scl.set_high();
        delay.delay_us(HALF_PULSE_US);
    }
    DataLine::Held
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WriteError<E> {
    /// The write did not finish within [`WRITE_LIMIT`].
    TimedOut,
    Bus(E),
}

/// Gives the display driver an I2C bus whose writes always end. Like the driver's own blocking write, a write blocks its
/// task until then. It is the asynchronous one underneath, because only that can be given up.
pub struct TimeLimited<B>(pub B);

impl<B: I2c> Write for TimeLimited<B> {
    type Error = WriteError<B::Error>;

    fn write(&mut self, address: u8, bytes: &[u8]) -> Result<(), Self::Error> {
        let start = Instant::now();
        let mut write = pin!(self.0.write(address, bytes));
        let mut context = Context::from_waker(Waker::noop());
        loop {
            if let Poll::Ready(result) = write.as_mut().poll(&mut context) {
                return result.map_err(WriteError::Bus);
            }
            if start.elapsed() >= WRITE_LIMIT {
                return Err(WriteError::TimedOut);
            }
        }
    }
}
