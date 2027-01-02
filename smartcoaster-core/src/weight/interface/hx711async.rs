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
use core::pin::pin;
use embassy_time::{Duration, Instant, Ticker, TimeoutError, Timer, with_deadline, with_timeout};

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
/// A new result takes up to 100 ms, or 400 ms after the chip has been reset. A flash erase can hold up the answer as well.
const ANSWER_TIME_LIMIT: Duration = Duration::from_secs(1);
/// While the driver waits for a result, it notes the time this often
const NOTE_TIME_EVERY: Duration = Duration::from_millis(10);
/// The chip replaces a result after about 90 ms, and spoils a reading that has not ended by then
const RESULT_IS_SAFE_FOR: Duration = Duration::from_millis(60);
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

    /// Waits until the chip has just put a new result in place. Gives a time before that, which is at most
    /// `NOTE_TIME_EVERY` earlier unless the processor was held up.
    ///
    /// The data line is also low while an old result waits. The chip may replace that one at any moment, and spoil a reading
    /// that has just begun.
    async fn wait_for_new_result(&mut self) -> Result<Instant, DataE> {
        let mut noted = Instant::now();
        // One wait for all of the time, so that it cannot miss the edge
        let mut falling_edge = pin!(self.data_pin.wait_for_falling_edge());
        loop {
            match with_timeout(NOTE_TIME_EVERY, falling_edge.as_mut()).await {
                Ok(result) => return result.map(|()| noted),
                Err(TimeoutError) => noted = Instant::now(),
            }
        }
    }

    /// Clocks out all bits of the result, and the pulses that set the gain
    async fn read_bits(&mut self, clock_ticker: &mut Ticker) -> Result<i32, Error<ClkE, DataE>> {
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
        let mut clock_ticker = Ticker::every(CLK_HALF_PERIOD);

        if !self.powered_up {
            self.power_up().await?;
        }

        // Only the waits have the limit. To stop during the pulses could leave the clock high, which turns the chip off
        let answer_by = Instant::now() + ANSWER_TIME_LIMIT;
        let mut data = loop {
            let before_result = with_deadline(answer_by, self.wait_for_new_result())
                .await
                .map_err(|_| Error::NoAnswer)?
                .map_err(Error::InPin)?;
            // Nothing may come between the wait and the first pulse
            let data = self.read_bits(&mut clock_ticker).await?;
            if before_result.elapsed() < RESULT_IS_SAFE_FOR {
                break data;
            }
            // The processor was held up, so the chip may have replaced the result during the reading
        };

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
