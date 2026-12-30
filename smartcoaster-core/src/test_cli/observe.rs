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

//! What the commands can see of the LEDs and the tasks.

use crate::led::led_control::LedOutput;
use core::cell::Cell;
use core::future::poll_fn;
use core::pin::pin;
use core::sync::atomic::{AtomicU32, Ordering};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_time::Instant;
use smart_leds::RGB8;

/// The last colours sent to the LEDs.
pub struct LedMirror<const LED_COUNT: usize>(
    Mutex<CriticalSectionRawMutex, Cell<[RGB8; LED_COUNT]>>,
);

impl<const LED_COUNT: usize> LedMirror<LED_COUNT> {
    pub const fn new() -> Self {
        Self(Mutex::new(Cell::new([RGB8::new(0, 0, 0); LED_COUNT])))
    }

    pub fn colours(&self) -> [RGB8; LED_COUNT] {
        self.0.lock(Cell::get)
    }
}

impl<const LED_COUNT: usize> Default for LedMirror<LED_COUNT> {
    fn default() -> Self {
        Self::new()
    }
}

/// Sends colours on to the real LEDs, and keeps a copy.
pub struct RecordedLeds<O, const LED_COUNT: usize> {
    pub leds: O,
    pub mirror: &'static LedMirror<LED_COUNT>,
}

impl<O: LedOutput<LED_COUNT>, const LED_COUNT: usize> LedOutput<LED_COUNT>
    for RecordedLeds<O, LED_COUNT>
{
    async fn write(&mut self, colours: &[RGB8; LED_COUNT]) {
        self.leds.write(colours).await;
        self.mirror.0.lock(|cell| cell.set(*colours));
    }
}

/// Records when a task last ran.
pub struct TaskWatch {
    pub name: &'static str,
    /// In milliseconds since start-up. It starts again after 49 days
    last_run: AtomicU32,
}

impl TaskWatch {
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            last_run: AtomicU32::new(0),
        }
    }

    pub fn last_run(&self) -> Instant {
        Instant::from_millis(self.last_run.load(Ordering::Relaxed).into())
    }

    /// Runs the task.
    pub async fn watch<T>(&self, task: impl Future<Output = T>) -> T {
        let mut task = pin!(task);
        poll_fn(|context| {
            let now = Instant::now().as_millis() as u32;
            self.last_run.store(now, Ordering::Relaxed);
            task.as_mut().poll(context)
        })
        .await
    }
}
