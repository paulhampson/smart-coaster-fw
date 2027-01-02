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

#![allow(
    dead_code,
    reason = "each test program uses a different part of this module"
)]

pub mod display;
pub mod drink_monitor;
pub mod errors;
pub mod golden;
pub mod hx711;
pub mod leds;
pub mod png;
pub mod screen_png;
pub mod screens;

use core::cell::Cell;
use core::pin::pin;
use core::task::{Context, Poll, Waker};
use embassy_futures::poll_once;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_time::{Duration, MockDriver, Timer};
use embedded_storage_async::nor_flash::{
    ErrorType, NorFlash, NorFlashError, NorFlashErrorKind, ReadNorFlash,
};
use smartcoaster_core::storage::settings::{
    SettingError, SettingValue, SettingsAccessor, SettingsAccessorId,
};
use smartcoaster_core::storage::storage_manager::StorageManagerSequentialStorage;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::Wake;

/// Runs a future to completion, moving the mock clock on by 1 µs each time it has to wait.
///
/// Every test shares the clock, so tests that use this, or one of the functions below, take turns. Do not use one inside
/// another.
pub fn run<F: Future>(future: F) -> F::Output {
    poll_with_clock(Duration::from_micros(1), 1_000_000, future)
}

/// Like `run`, for tasks that wait for longer. The clock moves on by 1 ms at a time.
pub fn run_slowly<F: Future>(future: F) -> F::Output {
    run_in_steps(Duration::from_millis(1), future)
}

/// Like `run_slowly`, with a longer or shorter time between polls.
pub fn run_in_steps<F: Future>(step: Duration, future: F) -> F::Output {
    poll_with_clock(step, 10 * 60 * 1000, future)
}

fn poll_with_clock<F: Future>(step: Duration, max_polls: usize, future: F) -> F::Output {
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    for _ in 0..max_polls {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
        MockDriver::get().advance(step);
    }
    panic!("future did not finish");
}

/// Runs the code, and gives `None` if it panics with a message that contains `known`. Any other panic carries on, so
/// that a test for a known bug cannot pass because of a different fault.
pub fn catch_known_panic<R>(known: &str, run: impl FnOnce() -> R) -> Option<R> {
    let payload = match catch_unwind(AssertUnwindSafe(run)) {
        Ok(result) => return Some(result),
        Err(payload) => payload,
    };
    let message = match payload.downcast_ref::<String>() {
        Some(message) => Some(message.as_str()),
        None => payload.downcast_ref::<&str>().copied(),
    };
    if !message.is_some_and(|message| message.contains(known)) {
        resume_unwind(payload);
    }
    None
}

/// Makes something live as long as the program, as the coaster's `static`s do.
pub fn leak<T>(value: T) -> &'static T {
    Box::leak(Box::new(value))
}

pub async fn wait_ms(time: u64) {
    Timer::after(Duration::from_millis(time)).await;
}

/// Runs a future with a pause after each step, as if its work took longer. The pause can change on the way.
pub async fn with_pauses<F: Future>(pause_ms: &Cell<u64>, future: F) -> F::Output {
    let mut future = pin!(future);
    loop {
        if let Poll::Ready(output) = poll_once(future.as_mut()) {
            return output;
        }
        wait_ms(pause_ms.get()).await;
    }
}

struct Woken(AtomicBool);

impl Wake for Woken {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Runs two tasks as an interrupt does on the coaster: as long as one of them has something to do, no task of a lower
/// priority runs. Gives the results once both are done, or are waiting for something else. Panics if they keep waking each
/// other, because then the coaster would hang.
pub fn run_in_interrupt<A: Future, B: Future>(
    first: A,
    second: B,
) -> (Option<A::Output>, Option<B::Output>) {
    let (mut first, mut second) = (pin!(first), pin!(second));
    let woken = [(); 2].map(|_| Arc::new(Woken(AtomicBool::new(true))));
    let wakers = woken.clone().map(Waker::from);
    let [mut for_first, mut for_second] = wakers.each_ref().map(Context::from_waker);
    let mut done = (None, None);

    for _ in 0..100 {
        let [is_first_woken, is_second_woken] = woken
            .each_ref()
            .map(|woken| woken.0.swap(false, Ordering::Relaxed));
        if !is_first_woken && !is_second_woken {
            return done;
        }
        if is_first_woken
            && done.0.is_none()
            && let Poll::Ready(output) = first.as_mut().poll(&mut for_first)
        {
            done.0 = Some(output);
        }
        if is_second_woken
            && done.1.is_none()
            && let Poll::Ready(output) = second.as_mut().poll(&mut for_second)
        {
            done.1 = Some(output);
        }
    }
    panic!("the two tasks keep waking each other");
}

/// A small log, and the settings after it. Firmware up to v2026.1.0 had them like this on the coaster. The log is now
/// larger, but is used in the same way. Tests that need its size use `FULL_LOG_RANGE`.
pub const LOG_RANGE: Range<u32> = 0..0x8000;
pub const SETTINGS_RANGE: Range<u32> = 0x8000..0xA000;

/// A log of the size that is on the coaster.
pub const FULL_LOG_RANGE: Range<u32> = 0..0x20_0000;

pub const SECTOR_SIZE: usize = 4096;
const ERASED: u8 = 0xFF;

/// Flash kept in memory, with the RP2040's sector size. A clone is another handle to the same flash.
#[derive(Clone)]
pub struct RamFlash {
    memory: Arc<Mutex<Vec<u8>>>,
    writes_fail: Arc<AtomicBool>,
    next_write_fails: Arc<AtomicBool>,
    erases_fail: Arc<AtomicBool>,
    /// How much more can be written before the power is lost
    steps_left: Arc<AtomicUsize>,
    erases: Arc<AtomicUsize>,
    reads: Arc<AtomicUsize>,
}

/// Steps in erasing a sector. If the power is lost after the first one, half of the sector is erased.
const ERASE_STEPS: usize = 2;

#[derive(Debug)]
pub enum RamFlashError {
    OutOfBounds,
    NotAligned,
    NotErased,
    Failed,
    PowerLost,
}

impl NorFlashError for RamFlashError {
    fn kind(&self) -> NorFlashErrorKind {
        match self {
            Self::OutOfBounds => NorFlashErrorKind::OutOfBounds,
            Self::NotAligned => NorFlashErrorKind::NotAligned,
            Self::NotErased | Self::Failed | Self::PowerLost => NorFlashErrorKind::Other,
        }
    }
}

impl RamFlash {
    pub fn new() -> Self {
        Self::with_size(SETTINGS_RANGE.end)
    }

    pub fn with_size(bytes: u32) -> Self {
        Self {
            memory: Arc::new(Mutex::new(vec![ERASED; bytes as usize])),
            writes_fail: Arc::default(),
            next_write_fails: Arc::default(),
            erases_fail: Arc::default(),
            steps_left: Arc::new(AtomicUsize::new(usize::MAX)),
            erases: Arc::default(),
            reads: Arc::default(),
        }
    }

    /// Flash that already holds something.
    pub fn with_contents(contents: Vec<u8>) -> Self {
        let flash = Self::with_size(contents.len() as u32);
        *flash.memory.lock().unwrap() = contents;
        flash
    }

    pub fn contents(&self) -> Vec<u8> {
        self.memory.lock().unwrap().clone()
    }

    /// How many sectors have been erased, or partly erased.
    pub fn erases(&self) -> usize {
        self.erases.load(Ordering::Relaxed)
    }

    /// How many times something has been read since this was last called.
    pub fn take_reads(&self) -> usize {
        self.reads.swap(0, Ordering::Relaxed)
    }

    /// Another flash with the same contents, and with power.
    pub fn copy(&self) -> Self {
        let copy = Self::with_size(self.capacity() as u32);
        copy.memory
            .lock()
            .unwrap()
            .copy_from_slice(&self.memory.lock().unwrap());
        copy
    }

    /// Turns the power off after this many more steps. Writing a byte is one step, and erasing a sector is two. An
    /// operation can therefore stop part-way. After that, everything fails until the power is on again.
    pub fn lose_power_after(&self, steps: usize) {
        self.steps_left.store(steps, Ordering::Relaxed);
    }

    /// Turns the power on again. Gives whether it had been lost.
    pub fn restore_power(&self) -> bool {
        self.steps_left.swap(usize::MAX, Ordering::Relaxed) == 0
    }

    fn check_power(&self) -> Result<(), RamFlashError> {
        match self.steps_left.load(Ordering::Relaxed) {
            0 => Err(RamFlashError::PowerLost),
            _ => Ok(()),
        }
    }

    /// Uses up to `wanted` steps, and gives how many there were.
    fn use_steps(&self, wanted: usize) -> usize {
        let left = self.steps_left.load(Ordering::Relaxed);
        let used = wanted.min(left);
        if left != usize::MAX {
            self.steps_left.store(left - used, Ordering::Relaxed);
        }
        used
    }

    /// Makes every write and erase fail and change nothing, or makes them work again.
    pub fn set_writes_fail(&self, fail: bool) {
        self.writes_fail.store(fail, Ordering::Relaxed);
    }

    /// Makes only the next write or erase fail and change nothing.
    pub fn fail_next_write(&self) {
        self.next_write_fails.store(true, Ordering::Relaxed);
    }

    /// Gives whether the write that `fail_next_write` asked for has failed.
    pub fn has_failed_write(&self) -> bool {
        !self.next_write_fails.load(Ordering::Relaxed)
    }

    /// Like `set_writes_fail`, for erases only.
    pub fn set_erases_fail(&self, fail: bool) {
        self.erases_fail.store(fail, Ordering::Relaxed);
    }

    fn check_writable(&self) -> Result<(), RamFlashError> {
        self.check_power()?;
        let fails_once = self.next_write_fails.swap(false, Ordering::Relaxed);
        if fails_once || self.writes_fail.load(Ordering::Relaxed) {
            return Err(RamFlashError::Failed);
        }
        Ok(())
    }
}

impl ErrorType for RamFlash {
    type Error = RamFlashError;
}

impl ReadNorFlash for RamFlash {
    const READ_SIZE: usize = 1;

    async fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), RamFlashError> {
        self.check_power()?;
        self.reads.fetch_add(1, Ordering::Relaxed);
        let flash = self.memory.lock().unwrap();
        let start = offset as usize;
        let source = flash
            .get(start..start + bytes.len())
            .ok_or(RamFlashError::OutOfBounds)?;
        bytes.copy_from_slice(source);
        Ok(())
    }

    fn capacity(&self) -> usize {
        self.memory.lock().unwrap().len()
    }
}

impl NorFlash for RamFlash {
    const WRITE_SIZE: usize = 1;
    const ERASE_SIZE: usize = SECTOR_SIZE;

    async fn erase(&mut self, from: u32, to: u32) -> Result<(), RamFlashError> {
        self.check_writable()?;
        if self.erases_fail.load(Ordering::Relaxed) {
            return Err(RamFlashError::Failed);
        }
        let (from, to) = (from as usize, to as usize);
        if from % SECTOR_SIZE != 0 || to % SECTOR_SIZE != 0 {
            return Err(RamFlashError::NotAligned);
        }
        let mut flash = self.memory.lock().unwrap();
        let sectors = flash.get_mut(from..to).ok_or(RamFlashError::OutOfBounds)?;
        for sector in sectors.chunks_mut(SECTOR_SIZE) {
            let steps = self.use_steps(ERASE_STEPS);
            self.erases.fetch_add(steps.min(1), Ordering::Relaxed);
            sector[..SECTOR_SIZE * steps / ERASE_STEPS].fill(ERASED);
        }
        self.check_power()
    }

    async fn write(&mut self, offset: u32, bytes: &[u8]) -> Result<(), RamFlashError> {
        self.check_writable()?;
        let mut flash = self.memory.lock().unwrap();
        let start = offset as usize;
        let target = flash
            .get_mut(start..start + bytes.len())
            .ok_or(RamFlashError::OutOfBounds)?;
        if target.iter().any(|byte| *byte != ERASED) {
            return Err(RamFlashError::NotErased);
        }
        let written = self.use_steps(bytes.len());
        target[..written].copy_from_slice(&bytes[..written]);
        self.check_power()
    }
}

pub type Storage = StorageManagerSequentialStorage<RamFlash>;
pub type SharedStorage = embassy_sync::mutex::Mutex<CriticalSectionRawMutex, Storage>;

/// The storage as the coaster finds it after a restart: only what is in flash is known.
pub async fn storage_after_restart(flash: &RamFlash) -> Storage {
    let mut storage = Storage::new();
    storage.initialise(flash.clone(), SETTINGS_RANGE).await;
    storage
}

/// Settings kept in memory. Stands in for the settings in flash.
#[derive(Default)]
pub struct MemorySettings(Mutex<Vec<(SettingsAccessorId, SettingValue)>>);

impl MemorySettings {
    pub fn with(values: &[(SettingsAccessorId, SettingValue)]) -> Self {
        Self(Mutex::new(values.to_vec()))
    }

    pub fn value(&self, id: SettingsAccessorId) -> Option<SettingValue> {
        let values = self.0.lock().unwrap();
        values.iter().find(|(i, _)| *i == id).map(|(_, v)| *v)
    }
}

impl SettingsAccessor for &MemorySettings {
    type Error = SettingError;

    async fn get_setting(&self, id: SettingsAccessorId) -> Option<SettingValue> {
        self.value(id)
    }

    async fn save_setting(
        &self,
        id: SettingsAccessorId,
        value: SettingValue,
    ) -> Result<(), Self::Error> {
        let mut values = self.0.lock().unwrap();
        values.retain(|(i, _)| *i != id);
        values.push((id, value));
        Ok(())
    }
}
