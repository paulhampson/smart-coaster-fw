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

//! Keeps a display or clock chip that does not answer from stopping the coaster.
//!
//! A reset of the RP2040 does not reset them. If it comes in the middle of a transfer, the device can hold the I2C data
//! line low, and then no transfer can start. The I2C driver would wait for that with no time limit.

use core::convert::Infallible;
use core::pin::pin;
use core::task::{Context, Poll, Waker};
use embassy_time::{Duration, Instant};
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal::i2c::{self, ErrorKind, ErrorType, Operation};
use embedded_hal_02::blocking::i2c::Write;
use embedded_hal_async::i2c::I2c;

/// The speed of the display's I2C bus, the most that the SH1106 allows.
pub const DISPLAY_FREQUENCY_HZ: u32 = 400_000;

/// How long a write to the display may take. The longest write, one row of the screen, takes about 4 ms.
pub const DISPLAY_WRITE_LIMIT: Duration = Duration::from_millis(50);

/// How long a transfer with the clock chip may take. The longest, reading the date and time, takes about 1 ms at 100 kHz.
/// The LEDs and the input wait for it, so this is shorter than one LED frame.
pub const CLOCK_TRANSFER_LIMIT: Duration = Duration::from_millis(3);

/// Half a clock pulse at 50 kHz, which is slower than the devices need.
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

/// Makes a device let go of the data line, if it holds it. Call this before the I2C driver takes the pins.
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
pub enum TransferError<E> {
    /// The transfer did not finish within the limit.
    TimedOut,
    Bus(E),
}

impl<E: i2c::Error> i2c::Error for TransferError<E> {
    fn kind(&self) -> ErrorKind {
        match self {
            Self::TimedOut => ErrorKind::Other,
            Self::Bus(e) => e.kind(),
        }
    }
}

/// Gives a device driver an I2C bus whose transfers always end. Like the I2C driver's own blocking transfers, they block
/// their task until then. Underneath are the asynchronous ones, because only those can be given up.
pub struct TimeLimited<B> {
    pub bus: B,
    /// How long one transfer may take
    pub limit: Duration,
}

/// Blocks until the transfer finishes, or the limit is reached.
fn finish<T, E>(
    transfer: impl Future<Output = Result<T, E>>,
    limit: Duration,
) -> Result<T, TransferError<E>> {
    let start = Instant::now();
    let mut transfer = pin!(transfer);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(result) = transfer.as_mut().poll(&mut context) {
            return result.map_err(TransferError::Bus);
        }
        if start.elapsed() >= limit {
            return Err(TransferError::TimedOut);
        }
    }
}

/// For the display driver
impl<B: I2c> Write for TimeLimited<B> {
    type Error = TransferError<B::Error>;

    fn write(&mut self, address: u8, bytes: &[u8]) -> Result<(), Self::Error> {
        finish(self.bus.write(address, bytes), self.limit)
    }
}

impl<B: I2c> ErrorType for TimeLimited<B> {
    type Error = TransferError<B::Error>;
}

/// For the clock chip's driver
impl<B: I2c> i2c::I2c for TimeLimited<B> {
    fn read(&mut self, address: u8, buffer: &mut [u8]) -> Result<(), Self::Error> {
        finish(self.bus.read(address, buffer), self.limit)
    }

    fn write(&mut self, address: u8, bytes: &[u8]) -> Result<(), Self::Error> {
        finish(self.bus.write(address, bytes), self.limit)
    }

    fn write_read(
        &mut self,
        address: u8,
        bytes: &[u8],
        buffer: &mut [u8],
    ) -> Result<(), Self::Error> {
        finish(self.bus.write_read(address, bytes, buffer), self.limit)
    }

    fn transaction(
        &mut self,
        address: u8,
        operations: &mut [Operation<'_>],
    ) -> Result<(), Self::Error> {
        finish(self.bus.transaction(address, operations), self.limit)
    }
}
