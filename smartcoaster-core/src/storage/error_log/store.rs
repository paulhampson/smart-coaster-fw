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

//! Keeps the error log in flash.
//!
//! The area holds a value for each of the places in the log, and one that says up to which number it has been cleared. The
//! entries of a cleared log stay in flash until others take their places.

use super::{CAPACITY, Change, ENTRY_BYTES, Entry, SharedErrorLog, StoredEntry, place};
use crate::logging::{error, warn};
use crate::storage::settings::StorageError;
use crate::storage::storage_manager::{StorageManager, StoredLogConfig};
use core::ops::Range;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use embassy_time::Instant;

/// The keys below this one are the places of the entries
const CLEARED_KEY: u16 = CAPACITY as u16;

enum Value {
    Entry(Entry),
    Cleared(u32),
}

fn value(key: u16, bytes: &[u8]) -> Option<Value> {
    if key == CLEARED_KEY {
        return Some(Value::Cleared(u32::from_le_bytes(bytes.try_into().ok()?)));
    }
    let entry = Entry::from_bytes(bytes.try_into().ok()?);
    let is_entry = entry.number > 0 && place(entry.number) == usize::from(key);
    is_entry.then_some(Value::Entry(entry))
}

/// Adds the errors that are in flash to the log. Call it once, before `store_errors`. Errors can be reported before.
///
/// An area that holds something else, or that cannot be read, is erased.
pub async fn load_error_log(
    nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
    area: &Range<u32>,
    log: &SharedErrorLog,
) {
    let mut storage = nv_storage.lock().await;
    let (mut newest, mut cleared) = (0, 0);
    let find_newest = |key, bytes: &[u8]| match value(key, bytes) {
        Some(Value::Entry(entry)) => newest = entry.number.max(newest),
        Some(Value::Cleared(number)) => cleared = number.max(cleared),
        None => {}
    };
    let read = storage.read_map(area, find_newest).await;
    newest = newest.max(cleared);
    if read.is_err() || newest == 0 {
        let area = StoredLogConfig {
            storage_range: area.clone(),
            allow_overwrite_old: true,
        };
        // Leaves sectors alone that are empty already
        if let Err(e) = storage.clear_log_data(&area).await {
            error!("Unable to erase the error log: {}", e);
        }
        return;
    }

    log.with(|log| log.begin_after(newest, cleared));
    // Twice, because there is no need then for room to hold all entries a second time
    let restore = |key, bytes: &[u8]| {
        if let Some(Value::Entry(entry)) = value(key, bytes) {
            log.with(|log| log.restore(entry));
        }
    };
    if let Err(e) = storage.read_map(area, restore).await {
        warn!("Unable to read all of the error log: {}", e);
    }
}

/// Stores what has changed in the log. If that fails, it is tried again after some minutes. The user can read the log
/// meanwhile.
pub async fn store_errors(
    nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
    area: &Range<u32>,
    log: &SharedErrorLog,
) {
    while let Some(change) = log.with(|log| log.next_to_store(Instant::now())) {
        let stored: Result<(), StorageError> = {
            let mut storage = nv_storage.lock().await;
            match change {
                Change::Cleared(number) => {
                    let bytes = number.to_le_bytes();
                    storage.store_in_map(area, CLEARED_KEY, &bytes).await
                }
                Change::Entry(StoredEntry(entry)) => {
                    let bytes: [u8; ENTRY_BYTES] = entry.to_bytes();
                    let key = place(entry.number) as u16;
                    storage.store_in_map(area, key, &bytes).await
                }
            }
        };
        let now = Instant::now();
        if let Err(e) = stored {
            warn!("Unable to store an error: {}", e);
            log.with(|log| log.set_not_stored(change, now));
            return;
        }
        log.with(|log| log.set_stored(change, now));
    }
}
