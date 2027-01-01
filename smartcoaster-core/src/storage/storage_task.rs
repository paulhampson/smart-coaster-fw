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

//! What the storage task does each time that it runs.

use crate::logging::error;
use crate::storage::error_log::store::store_errors;
use crate::storage::error_log::{ErrorKind, SharedErrorLog};
use crate::storage::historical::manager::{is_log_write_waiting, process_log_queues};
use crate::storage::settings::accessor::{is_save_waiting, process_save_queue};
use crate::storage::storage_manager::StorageManager;
use core::ops::Range;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use embassy_sync::signal::Signal;

/// The user has confirmed that the coaster is to restart in update mode.
pub static UPDATE_MODE_REQUEST: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// Writes everything that is waiting to flash. Then, if the user asked for update mode, calls `start_update_mode`, which
/// restarts the coaster and returns only if it could not.
pub async fn process_waiting<E>(
    nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
    error_log_area: &Range<u32>,
    error_log: &SharedErrorLog,
    start_update_mode: impl FnOnce() -> Result<(), E>,
) {
    // Looked at first, so that everything from before the request is written
    let is_update_mode_wanted = UPDATE_MODE_REQUEST.try_take().is_some();
    loop {
        process_save_queue(nv_storage).await;
        process_log_queues(nv_storage).await;
        // A failed write leaves the ones behind it for the next pass. There is none after a restart. This ends, because
        // the one that failed is not tried again
        let is_done = !is_save_waiting().await && !is_log_write_waiting().await;
        if is_done || !is_update_mode_wanted {
            break;
        }
    }
    store_errors(nv_storage, error_log_area, error_log).await;
    if is_update_mode_wanted && start_update_mode().is_err() {
        error!("Unable to start update mode");
        error_log.happen(ErrorKind::SettingNotSaved);
    }
}
