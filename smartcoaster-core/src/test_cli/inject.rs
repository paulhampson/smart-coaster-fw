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

//! Puts chosen readings and faults in place of those of the scale and the clock.

use super::readings::ReadingLog;
use crate::weight::interface::AsyncStrainGaugeInterface;
use core::cell::Cell;
use core::sync::atomic::{AtomicBool, Ordering};
use ds323x::{DateTimeAccess, NaiveDateTime};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;

/// What a 24-bit converter can give.
const READINGS: core::ops::RangeInclusive<i32> = -0x80_0000..=0x7F_FFFF;

/// What the scale should give.
pub struct WeightControl(Mutex<CriticalSectionRawMutex, Cell<Replacement>>);

#[derive(Clone, Copy)]
struct Replacement {
    counts: Option<i32>,
    noise: u32,
    fault: bool,
    random: u32,
}

impl WeightControl {
    pub const fn new() -> Self {
        Self(Mutex::new(Cell::new(Replacement {
            counts: None,
            noise: 0,
            fault: false,
            random: 0x2545_F491,
        })))
    }

    fn change(&self, change: impl FnOnce(&mut Replacement)) {
        self.0.lock(|cell| {
            let mut replacement = cell.get();
            change(&mut replacement);
            cell.set(replacement);
        });
    }

    /// `None` uses the real readings.
    pub fn set_counts(&self, counts: Option<i32>) {
        self.change(|r| r.counts = counts);
    }

    /// Adds up to this much, up or down, to each replaced reading.
    pub(super) fn set_noise(&self, noise: u32) {
        self.change(|r| r.noise = noise);
    }

    pub(super) fn set_fault(&self, fault: bool) {
        self.change(|r| r.fault = fault);
    }

    fn reading(&self, real: i32) -> Option<i32> {
        let mut reading = None;
        self.change(|r| {
            // A xorshift generator, so the noise is the same in each run
            r.random ^= r.random << 13;
            r.random ^= r.random >> 17;
            r.random ^= r.random << 5;
            let noise = (r.random % (2 * r.noise + 1)) as i32 - r.noise as i32;
            reading = match r.fault {
                true => None,
                false => Some(r.counts.map_or(real, |counts| {
                    (counts + noise).clamp(*READINGS.start(), *READINGS.end())
                })),
            };
        });
        reading
    }
}

impl Default for WeightControl {
    fn default() -> Self {
        Self::new()
    }
}

/// Stands between the scale and its driver. Readings still arrive when the real ones do.
pub struct TestGauge<G> {
    pub gauge: G,
    pub control: &'static WeightControl,
    pub log: &'static ReadingLog,
}

#[derive(Debug)]
pub enum GaugeError<E> {
    Real(E),
    Injected,
}

impl<G: AsyncStrainGaugeInterface> AsyncStrainGaugeInterface for TestGauge<G> {
    type Error = GaugeError<G::Error>;

    async fn initialize(&mut self) -> Result<(), Self::Error> {
        self.gauge.initialize().await.map_err(GaugeError::Real)
    }

    async fn get_next_reading(&mut self) -> Result<i32, Self::Error> {
        self.log.begin();
        let real = self.gauge.get_next_reading().await;
        self.log.add(real.as_ref().ok().copied());
        let real = real.map_err(GaugeError::Real)?;
        self.control.reading(real).ok_or(GaugeError::Injected)
    }

    async fn power_down(&mut self) -> Result<(), Self::Error> {
        self.gauge.power_down().await.map_err(GaugeError::Real)
    }

    async fn power_up(&mut self) -> Result<(), Self::Error> {
        self.gauge.power_up().await.map_err(GaugeError::Real)
    }

    fn get_adc_bit_count(&self) -> usize {
        self.gauge.get_adc_bit_count()
    }
}

/// Stands between the clock chip and the clock task. While `fault` is set, every access fails.
pub struct TestClock<C> {
    pub clock: C,
    pub fault: &'static AtomicBool,
}

#[derive(Debug)]
pub enum ClockError<E> {
    Real(E),
    Injected,
}

impl<C: DateTimeAccess> TestClock<C> {
    fn access<T>(
        &mut self,
        access: impl FnOnce(&mut C) -> Result<T, C::Error>,
    ) -> Result<T, ClockError<C::Error>> {
        if self.fault.load(Ordering::Relaxed) {
            return Err(ClockError::Injected);
        }
        access(&mut self.clock).map_err(ClockError::Real)
    }
}

impl<C: DateTimeAccess> DateTimeAccess for TestClock<C> {
    type Error = ClockError<C::Error>;

    fn datetime(&mut self) -> Result<NaiveDateTime, Self::Error> {
        self.access(C::datetime)
    }

    fn set_datetime(&mut self, time: &NaiveDateTime) -> Result<(), Self::Error> {
        self.access(|clock| clock.set_datetime(time))
    }
}
