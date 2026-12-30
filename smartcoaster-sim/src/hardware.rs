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

//! Stand-ins for the parts around the RP2040.

use chrono::{NaiveDateTime, TimeDelta};
use core::convert::Infallible;
use core::future::poll_fn;
use core::task::Poll;
use ds323x::DateTimeAccess;
use embassy_time::{Duration, Instant, Timer};
use embedded_hal::digital::{ErrorType, InputPin};
use embedded_hal_async::digital::Wait;
use embedded_storage_async::nor_flash::{
    ErrorType as FlashErrorType, NorFlash, NorFlashError, NorFlashErrorKind, ReadNorFlash,
};
use sh1106::interface::DisplayInterface;
use smart_leds::RGB8;
use smartcoaster_core::led::led_control::LedOutput;
use smartcoaster_core::weight::interface::AsyncStrainGaugeInterface;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::task::Waker;

pub const LED_COUNT: usize = 12;

/// The converter takes 10 readings a second.
const READING_TIME: Duration = Duration::from_millis(100);
/// What an empty coaster reads, and how much that varies, up or down.
const EMPTY_COUNTS: i32 = 84_000;
const NOISE_COUNTS: u32 = 40;

/// A line with a pull-up. A clone is another handle to the same line. It counts edges, as the interrupt hardware does,
/// so that a wait cannot miss one.
#[derive(Clone, Default)]
pub struct Pin(Rc<PinState>);

#[derive(Default)]
struct PinState {
    low: Cell<bool>,
    rises: Cell<usize>,
    falls: Cell<usize>,
    wakers: RefCell<Vec<Waker>>,
}

impl Pin {
    pub fn pull_low(&self, low: bool) {
        if self.0.low.replace(low) != low {
            let edges = if low { &self.0.falls } else { &self.0.rises };
            edges.set(edges.get() + 1);
            for waker in self.0.wakers.take() {
                waker.wake();
            }
        }
    }

    async fn until(&self, done: impl Fn(&PinState) -> bool) -> Result<(), Infallible> {
        poll_fn(|context| {
            if done(&self.0) {
                return Poll::Ready(Ok(()));
            }
            let mut wakers = self.0.wakers.borrow_mut();
            if !wakers.iter().any(|w| w.will_wake(context.waker())) {
                wakers.push(context.waker().clone());
            }
            Poll::Pending
        })
        .await
    }
}

impl ErrorType for Pin {
    type Error = Infallible;
}

impl InputPin for Pin {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        Ok(!self.0.low.get())
    }

    fn is_low(&mut self) -> Result<bool, Infallible> {
        Ok(self.0.low.get())
    }
}

impl Wait for Pin {
    async fn wait_for_high(&mut self) -> Result<(), Infallible> {
        self.until(|pin| !pin.low.get()).await
    }

    async fn wait_for_low(&mut self) -> Result<(), Infallible> {
        self.until(|pin| pin.low.get()).await
    }

    async fn wait_for_rising_edge(&mut self) -> Result<(), Infallible> {
        let rises = self.0.rises.get();
        self.until(|pin| pin.rises.get() != rises).await
    }

    async fn wait_for_falling_edge(&mut self) -> Result<(), Infallible> {
        let falls = self.0.falls.get();
        self.until(|pin| pin.falls.get() != falls).await
    }

    async fn wait_for_any_edge(&mut self) -> Result<(), Infallible> {
        let edges = self.0.rises.get() + self.0.falls.get();
        self.until(|pin| pin.rises.get() + pin.falls.get() != edges)
            .await
    }
}

/// An empty coaster. Tests put weights in place of its readings.
pub struct LoadCell {
    random: u32,
}

impl LoadCell {
    pub fn new() -> Self {
        Self {
            random: 0x9E37_79B9,
        }
    }
}

impl AsyncStrainGaugeInterface for LoadCell {
    type Error = Infallible;

    async fn initialize(&mut self) -> Result<(), Infallible> {
        Ok(())
    }

    async fn get_next_reading(&mut self) -> Result<i32, Infallible> {
        Timer::after(READING_TIME).await;
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        let noise = self.random % (2 * NOISE_COUNTS + 1);
        Ok(EMPTY_COUNTS + noise as i32 - NOISE_COUNTS as i32)
    }

    async fn power_down(&mut self) -> Result<(), Infallible> {
        Ok(())
    }

    async fn power_up(&mut self) -> Result<(), Infallible> {
        Ok(())
    }

    fn get_adc_bit_count(&self) -> usize {
        24
    }
}

/// A clock chip that keeps the time of the simulated clock.
#[derive(Clone)]
pub struct ClockChip(Rc<Cell<(NaiveDateTime, Instant)>>);

impl ClockChip {
    pub fn new(time: NaiveDateTime) -> Self {
        Self(Rc::new(Cell::new((time, Instant::now()))))
    }

    pub fn now(&self) -> NaiveDateTime {
        let (time, set_at) = self.0.get();
        time + TimeDelta::milliseconds(set_at.elapsed().as_millis() as i64)
    }
}

impl DateTimeAccess for ClockChip {
    type Error = Infallible;

    fn datetime(&mut self) -> Result<NaiveDateTime, Infallible> {
        // The chip counts whole seconds
        let now = self.now();
        Ok(now - TimeDelta::nanoseconds(now.and_utc().timestamp_subsec_nanos().into()))
    }

    fn set_datetime(&mut self, time: &NaiveDateTime) -> Result<(), Infallible> {
        self.0.set((*time, Instant::now()));
        Ok(())
    }
}

#[derive(Clone, Default)]
pub struct LedRing(pub Rc<Cell<[RGB8; LED_COUNT]>>);

impl LedOutput<LED_COUNT> for LedRing {
    async fn write(&mut self, colours: &[RGB8; LED_COUNT]) {
        self.0.set(*colours);
    }
}

/// A display that accepts everything. The recorder in front of it keeps the picture.
pub struct Panel;

impl DisplayInterface for Panel {
    type Error = Infallible;

    fn init(&mut self) -> Result<(), Infallible> {
        Ok(())
    }

    fn send_commands(&mut self, _: &[u8]) -> Result<(), Infallible> {
        Ok(())
    }

    fn send_data(&mut self, _: &[u8]) -> Result<(), Infallible> {
        Ok(())
    }
}

const SECTOR_SIZE: usize = 4096;
const ERASED: u8 = 0xFF;

/// Flash kept in memory, with the RP2040's sector size. A clone is another handle to the same flash.
#[derive(Clone)]
pub struct Flash(Arc<Mutex<Vec<u8>>>);

#[derive(Debug)]
pub struct FlashError(NorFlashErrorKind);

impl NorFlashError for FlashError {
    fn kind(&self) -> NorFlashErrorKind {
        self.0
    }
}

impl Flash {
    /// Flash that holds `contents`, and is erased after them.
    pub fn new(mut contents: Vec<u8>, size: usize) -> Self {
        contents.resize(size, ERASED);
        Self(Arc::new(Mutex::new(contents)))
    }

    pub fn contents(&self) -> Vec<u8> {
        self.0.lock().unwrap().clone()
    }

    fn on_range<T>(
        &self,
        start: u32,
        length: usize,
        action: impl FnOnce(&mut [u8]) -> Result<T, NorFlashErrorKind>,
    ) -> Result<T, FlashError> {
        let start = start as usize;
        let mut flash = self.0.lock().unwrap();
        let range = flash.get_mut(start..start + length);
        range
            .ok_or(NorFlashErrorKind::OutOfBounds)
            .and_then(action)
            .map_err(FlashError)
    }
}

impl FlashErrorType for Flash {
    type Error = FlashError;
}

impl ReadNorFlash for Flash {
    const READ_SIZE: usize = 1;

    async fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), FlashError> {
        self.on_range(offset, bytes.len(), |flash| {
            bytes.copy_from_slice(flash);
            Ok(())
        })
    }

    fn capacity(&self) -> usize {
        self.0.lock().unwrap().len()
    }
}

impl NorFlash for Flash {
    const WRITE_SIZE: usize = 1;
    const ERASE_SIZE: usize = SECTOR_SIZE;

    async fn erase(&mut self, from: u32, to: u32) -> Result<(), FlashError> {
        if !from.is_multiple_of(SECTOR_SIZE as u32) || !to.is_multiple_of(SECTOR_SIZE as u32) {
            return Err(FlashError(NorFlashErrorKind::NotAligned));
        }
        self.on_range(from, (to - from) as usize, |flash| {
            flash.fill(ERASED);
            Ok(())
        })
    }

    async fn write(&mut self, offset: u32, bytes: &[u8]) -> Result<(), FlashError> {
        self.on_range(offset, bytes.len(), |flash| {
            if flash.iter().any(|byte| *byte != ERASED) {
                return Err(NorFlashErrorKind::Other);
            }
            flash.copy_from_slice(bytes);
            Ok(())
        })
    }
}
