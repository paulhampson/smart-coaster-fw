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

use crate::drink_monitor::log_data::DrinkMonitorLogData;
use crate::storage::historical::manager::{LOG_STORE, process_log_queues};
use crate::storage::settings::StorageError;
use crate::storage::storage_manager::{StorageManager, StoredLogConfig};
use chrono::{NaiveDateTime, TimeDelta};
use core::sync::atomic::{AtomicU32, Ordering};
use embassy_futures::yield_now;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use embassy_sync::signal::Signal;

#[derive(Clone, Copy)]
enum Work {
    /// Write records of no consumption, one minute apart
    Fill {
        records: u32,
        last: NaiveDateTime,
    },
    Clear,
}

#[derive(Clone, Copy)]
struct Request {
    number: u32,
    work: Work,
}

/// Does the work of `log fill` and `log clear`. Both hold up the other tasks of their executor, and all those of a lower
/// priority, so they must not run in the one that carries out the commands. That one has the scale and the LEDs too, and
/// a higher priority than the display.
pub struct LogFiller {
    requests: AtomicU32,
    request: Signal<CriticalSectionRawMutex, Request>,
    /// The number of the request that is done, and how it went
    done: Signal<CriticalSectionRawMutex, (u32, Result<(), StorageError>)>,
}

impl LogFiller {
    pub const fn new() -> Self {
        Self {
            requests: AtomicU32::new(0),
            request: Signal::new(),
            done: Signal::new(),
        }
    }

    /// Has records of no consumption written, one minute apart, and waits for it.
    pub(super) async fn fill(&self, records: u32, last: NaiveDateTime) -> Result<(), StorageError> {
        self.request(Work::Fill { records, last }).await
    }

    /// Has all records removed, and waits for it.
    pub(super) async fn clear(&self) -> Result<(), StorageError> {
        self.request(Work::Clear).await
    }

    async fn request(&self, work: Work) -> Result<(), StorageError> {
        // Only one task asks
        let number = self.requests.load(Ordering::Relaxed).wrapping_add(1);
        self.requests.store(number, Ordering::Relaxed);
        self.request.signal(Request { number, work });
        loop {
            // An earlier request can end now, if the computer did not wait for it
            let (done, result) = self.done.wait().await;
            if done == number {
                return result;
            }
        }
    }

    /// Runs for ever. Use the executor of the storage task.
    pub async fn run(
        &self,
        storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
        log: &StoredLogConfig,
    ) -> ! {
        loop {
            let request = self.request.wait().await;
            let result = match request.work {
                Work::Fill { records, last } => write(records, last, storage, log).await,
                Work::Clear => storage.lock().await.clear_log_data(log).await,
            };
            self.done.signal((request.number, result));
        }
    }
}

impl Default for LogFiller {
    fn default() -> Self {
        Self::new()
    }
}

async fn write(
    records: u32,
    last: NaiveDateTime,
    storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
    log: &StoredLogConfig,
) -> Result<(), StorageError> {
    for minutes_before in (0..records).rev() {
        let time = last - TimeDelta::minutes(minutes_before.into());
        let record = DrinkMonitorLogData::default();
        let mut queue = LOG_STORE.lock().await;
        queue.queue_write(log, time, record, false)?;
        drop(queue);
        process_log_queues(storage).await;
        yield_now().await;
    }
    Ok(())
}
