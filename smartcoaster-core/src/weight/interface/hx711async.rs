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

use crate::weight::interface::AsyncStrainGaugeInterface;
use core::sync::atomic::{AtomicI32, Ordering};
use embassy_time::{Duration, Instant, Ticker, Timer, with_timeout};

#[allow(dead_code)]
pub enum Hx711Gain {
    Gain128,
    Gain64,
    Gain32ChannelB,
}

impl Hx711Gain {
    fn tick_count(&self) -> usize {
        match self {
            Hx711Gain::Gain128 => 25,
            Hx711Gain::Gain64 => 27,
            Hx711Gain::Gain32ChannelB => 26,
        }
    }
}

const POWER_MODE_CHANGE_DELAY: Duration = Duration::from_micros(60);
const CLK_HALF_PERIOD: Duration = Duration::from_micros(1);
/// A conversion takes 100 ms, or 400 ms after the chip has been reset. A flash erase can hold up the answer as well.
const ANSWER_TIME_LIMIT: Duration = Duration::from_secs(1);
const VALID_DATA_BITS: usize = 24;

#[derive(Debug)]
pub enum Error<OutPinE, InPinE> {
    OutPin(OutPinE),
    InPin(InPinE),
    /// The chip did not have a reading ready in time, for example because it is unplugged
    NoAnswer,
}

pub struct Hx711Async<CLK, DATA> {
    clock_pin: CLK,
    data_pin: DATA,
    gain_clocks: usize,
    powered_up: bool,
}

#[allow(dead_code)]
impl<CLK, DATA, ClkE, DataE> Hx711Async<CLK, DATA>
where
    CLK: embedded_hal::digital::OutputPin<Error = ClkE>,
    DATA: embedded_hal_async::digital::Wait<Error = DataE>
        + embedded_hal::digital::InputPin<Error = DataE>,
{
    pub fn new(clock_pin: CLK, data_pin: DATA, gain: Hx711Gain) -> Self {
        Self {
            clock_pin,
            data_pin,
            gain_clocks: gain.tick_count(),
            powered_up: false,
        }
    }

    pub fn set_gain(&mut self, gain: Hx711Gain) {
        self.gain_clocks = gain.tick_count();
    }
}

/// THROWAWAY: mode, offset us, width us, period us, duration us, level at the start
pub static TRIAL: [AtomicI32; 6] = [const { AtomicI32::new(0) }; 6];

impl<CLK, DATA, ClkE, DataE> Hx711Async<CLK, DATA>
where
    CLK: embedded_hal::digital::OutputPin<Error = ClkE>,
    DATA: embedded_hal_async::digital::Wait<Error = DataE>
        + embedded_hal::digital::InputPin<Error = DataE>,
{
    /// The next update that should end at about this time: when the line rose and fell. It is left unread.
    async fn see_update(&mut self, expected: Instant) -> Option<(Instant, Instant)> {
        Timer::at(expected - Duration::from_millis(3)).await;
        let limit = expected + Duration::from_millis(5);
        while self.data_pin.is_low().ok()? {
            if Instant::now() > limit {
                return None;
            }
        }
        let rise = Instant::now();
        while self.data_pin.is_high().ok()? {
            if Instant::now() > limit {
                return None;
            }
        }
        Some((rise, Instant::now()))
    }

    async fn trial(&mut self) -> Result<i32, Error<ClkE, DataE>> {
        static COUNT: AtomicI32 = AtomicI32::new(0);
        let n = COUNT.load(Ordering::Relaxed);
        COUNT.store(n + 1, Ordering::Relaxed);
        for value in &TRIAL {
            value.store(0, Ordering::Relaxed);
        }
        let mode = n % 2;
        let offset = (n / 2 * 37 % 121) * 10 - 900;
        // Two updates without a read, to find the period
        for _ in 0..2 {
            with_timeout(ANSWER_TIME_LIMIT, self.data_pin.wait_for_falling_edge())
                .await
                .map_err(|_| Error::NoAnswer)?
                .map_err(Error::InPin)?;
        }
        let a = Instant::now();
        with_timeout(ANSWER_TIME_LIMIT, self.data_pin.wait_for_falling_edge())
            .await
            .map_err(|_| Error::NoAnswer)?
            .map_err(Error::InPin)?;
        let b = Instant::now();
        let Some((_, f1)) = self.see_update(b + (b - a)).await else {
            TRIAL[0].store(-1, Ordering::Relaxed);
            return Err(Error::NoAnswer);
        };
        let Some((r2, f2)) = self.see_update(f1 + (b - a)).await else {
            TRIAL[0].store(-2, Ordering::Relaxed);
            return Err(Error::NoAnswer);
        };
        let period = f2 - f1;
        // The line should rise for the next update now
        let rise = r2 + period;
        let start = if offset < 0 {
            rise - Duration::from_micros(-offset as u64)
        } else {
            rise + Duration::from_micros(offset as u64)
        };
        Timer::at(start - Duration::from_micros(300)).await;
        while Instant::now() < start {}
        let level = self.data_pin.is_high().map_err(Error::InPin)?;
        let begun = Instant::now();
        let result = if mode == 0 {
            self.read_old().await
        } else {
            self.read_fixed().await
        };
        let duration = begun.elapsed().as_micros() as i32;
        let values = [
            mode,
            offset,
            (f2 - r2).as_micros() as i32,
            period.as_micros() as i32,
            duration,
            level as i32,
        ];
        for (place, value) in TRIAL.iter().zip(values) {
            place.store(value, Ordering::Relaxed);
        }
        result
    }

    async fn read_old(&mut self) -> Result<i32, Error<ClkE, DataE>> {
        let mut clock_ticker = Ticker::every(CLK_HALF_PERIOD);

        if !self.powered_up {
            self.power_up().await?;
        }

        // DOUT goes low when conversion is ready
        with_timeout(ANSWER_TIME_LIMIT, self.data_pin.wait_for_low())
            .await
            .map_err(|_| Error::NoAnswer)?
            .map_err(Error::InPin)?;
        let mut data: i32 = 0;

        clock_ticker.next().await;
        for _ in 0..self.gain_clocks {
            data = data << 1;
            self.clock_pin.set_high().map_err(Error::OutPin)?;
            clock_ticker.next().await;
            self.clock_pin.set_low().map_err(Error::OutPin)?;
            let data_sample = self.data_pin.is_high().map_err(Error::InPin)?;
            if data_sample {
                data |= 0x1;
            }
            clock_ticker.next().await;
        }

        let data_bits_to_discard = self.gain_clocks - VALID_DATA_BITS;
        data = data >> data_bits_to_discard;
        let data_mask = (1 << VALID_DATA_BITS) - 1;
        data = data & data_mask;
        // extend sign if bit 24 is 1
        if (data >> 23) & 0x1 == 0x1 {
            data |= 0xFF000000u32 as i32;
        }
        Ok(data)
    }

    async fn read_fixed(&mut self) -> Result<i32, Error<ClkE, DataE>> {
        let mut clock_ticker = Ticker::every(CLK_HALF_PERIOD);

        if !self.powered_up {
            self.power_up().await?;
        }

        with_timeout(ANSWER_TIME_LIMIT, async {
            loop {
                self.data_pin.wait_for_falling_edge().await?;
                if self.data_pin.is_low()? {
                    return Ok(());
                }
            }
        })
        .await
        .map_err(|_| Error::NoAnswer)?
        .map_err(Error::InPin)?;
        let mut data: i32 = 0;

        for _ in 0..self.gain_clocks {
            data = data << 1;
            self.clock_pin.set_high().map_err(Error::OutPin)?;
            clock_ticker.next().await;
            self.clock_pin.set_low().map_err(Error::OutPin)?;
            let data_sample = self.data_pin.is_high().map_err(Error::InPin)?;
            if data_sample {
                data |= 0x1;
            }
            clock_ticker.next().await;
        }

        let data_bits_to_discard = self.gain_clocks - VALID_DATA_BITS;
        data = data >> data_bits_to_discard;
        let data_mask = (1 << VALID_DATA_BITS) - 1;
        data = data & data_mask;
        // extend sign if bit 24 is 1
        if (data >> 23) & 0x1 == 0x1 {
            data |= 0xFF000000u32 as i32;
        }
        Ok(data)
    }
}

impl<CLK, DATA, ClkE, DataE> AsyncStrainGaugeInterface for Hx711Async<CLK, DATA>
where
    CLK: embedded_hal::digital::OutputPin<Error = ClkE>,
    DATA: embedded_hal_async::digital::Wait<Error = DataE>
        + embedded_hal::digital::InputPin<Error = DataE>,
{
    type Error = Error<ClkE, DataE>;

    async fn initialize(&mut self) -> Result<(), Self::Error> {
        self.power_up().await
    }

    async fn get_next_reading(&mut self) -> Result<i32, Self::Error> {
        self.trial().await
    }

    async fn power_down(&mut self) -> Result<(), Self::Error> {
        self.clock_pin.set_high().map_err(Error::OutPin)?;
        Timer::after(POWER_MODE_CHANGE_DELAY).await;
        self.powered_up = false;
        Ok(())
    }

    async fn power_up(&mut self) -> Result<(), Self::Error> {
        self.clock_pin.set_low().map_err(Error::OutPin)?;
        Timer::after(POWER_MODE_CHANGE_DELAY).await;
        self.powered_up = true;
        Ok(())
    }

    fn get_adc_bit_count(&self) -> usize {
        VALID_DATA_BITS
    }
}
