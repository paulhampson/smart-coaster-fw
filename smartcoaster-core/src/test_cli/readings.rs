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

use core::cell::RefCell;
use core::sync::atomic::{AtomicU32, Ordering};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_time::Instant;
use embedded_hal::digital::{ErrorType, OutputPin};
use heapless::HistoryBuffer;

/// 8 seconds of them while monitoring.
pub const KEPT_READINGS: usize = 32;

/// What the scale's driver gave, whatever a command puts in its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScaleReading {
    /// From 1, for the first since start-up
    pub number: u32,
    /// In milliseconds since start-up. It starts again after 49 days
    pub ms: u32,
    /// `None` if the driver gave an error
    pub counts: Option<i32>,
    /// The longest time that the clock line was high, in microseconds. More than 60 resets the HX711
    pub high_us: u32,
    pub trial: [i32; 6],
}

/// The last readings. Only the weighing task adds to it.
pub struct ReadingLog {
    readings: Mutex<CriticalSectionRawMutex, RefCell<HistoryBuffer<ScaleReading, KEPT_READINGS>>>,
    /// In the reading that is being taken
    longest_high_us: AtomicU32,
}

impl ReadingLog {
    pub const fn new() -> Self {
        Self {
            readings: Mutex::new(RefCell::new(HistoryBuffer::new())),
            longest_high_us: AtomicU32::new(0),
        }
    }

    pub(super) fn begin(&self) {
        self.longest_high_us.store(0, Ordering::Relaxed);
    }

    /// Ends the reading that was begun.
    pub(super) fn add(&self, counts: Option<i32>) {
        let ms = Instant::now().as_millis() as u32;
        let high_us = self.longest_high_us.load(Ordering::Relaxed);
        self.readings.lock(|readings| {
            let mut readings = readings.borrow_mut();
            let number = readings.recent().map_or(1, |last| last.number + 1);
            readings.write(ScaleReading {
                number,
                ms,
                counts,
                high_us,
                trial: core::array::from_fn(|i| {
                    crate::weight::interface::hx711async::TRIAL[i].load(Ordering::Relaxed)
                }),
            });
        });
    }

    /// The oldest one that is kept and has a higher number than this.
    pub fn next_after(&self, number: u32) -> Option<ScaleReading> {
        self.readings.lock(|readings| {
            let readings = readings.borrow();
            let mut readings = readings.oldest_ordered();
            readings.find(|reading| reading.number > number).copied()
        })
    }
}

impl Default for ReadingLog {
    fn default() -> Self {
        Self::new()
    }
}

/// Passes the levels of the scale's clock line on, and measures how long it is high.
pub struct TimedClock<P> {
    pin: P,
    log: &'static ReadingLog,
    high_since: Instant,
}

impl<P> TimedClock<P> {
    pub fn new(pin: P, log: &'static ReadingLog) -> Self {
        Self {
            pin,
            log,
            high_since: Instant::MIN,
        }
    }
}

impl<P: ErrorType> ErrorType for TimedClock<P> {
    type Error = P::Error;
}

impl<P: OutputPin> OutputPin for TimedClock<P> {
    // The clock is read before the line rises and after it falls, so the time is never too short
    fn set_high(&mut self) -> Result<(), P::Error> {
        self.high_since = Instant::now();
        self.pin.set_high()
    }

    fn set_low(&mut self) -> Result<(), P::Error> {
        let result = self.pin.set_low();
        let high_us = self.high_since.elapsed().as_micros() as u32;
        let longest = &self.log.longest_high_us;
        // The RP2040 has no atomic maximum, and only one task uses it
        longest.store(
            longest.load(Ordering::Relaxed).max(high_us),
            Ordering::Relaxed,
        );
        result
    }
}
