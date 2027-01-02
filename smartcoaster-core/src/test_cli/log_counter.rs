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

//! Counts the records of the history for `log read`.

use crate::storage::storage_manager::{LogRecord, StorageManager, StoredLogConfig};
use core::ops::ControlFlow;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use embassy_sync::signal::Signal;

/// Reads the history in the executor of the storage task, as the firmware itself does. The commands run in the
/// high-priority executor, where a long read would hold up the LEDs and the scale.
pub struct LogCounter {
    request: Signal<CriticalSectionRawMutex, ()>,
    /// `None` if the history cannot be read
    count: Signal<CriticalSectionRawMutex, Option<usize>>,
}

impl LogCounter {
    pub const fn new() -> Self {
        Self {
            request: Signal::new(),
            count: Signal::new(),
        }
    }

    /// Carries out the requests. Run this in the executor of the storage task.
    pub async fn run(
        &self,
        storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
        log: &StoredLogConfig,
    ) -> ! {
        loop {
            self.request.wait().await;
            self.count.signal(count(storage, log).await);
        }
    }

    pub(super) async fn read(&self) -> Option<usize> {
        self.request.signal(());
        self.count.wait().await
    }
}

impl Default for LogCounter {
    fn default() -> Self {
        Self::new()
    }
}

/// Gives nothing if the history cannot be read.
pub(super) async fn count(
    storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
    log: &StoredLogConfig,
) -> Option<usize> {
    let mut storage = storage.lock().await;
    let mut count = 0;
    let add = async |_: &LogRecord| {
        count += 1;
        ControlFlow::Continue(())
    };
    storage.read_log(log, add).await.ok()?;
    Some(count)
}
