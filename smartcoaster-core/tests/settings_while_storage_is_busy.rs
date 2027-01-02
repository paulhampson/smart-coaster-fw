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

//! CT-STO, in part: tasks can read settings while the storage is in use for a long time. NVM-02, NVM-05.
//!
//! The settings are shared through a `static`, so this file has only one test.

mod common;

use common::{
    RamFlash, SharedStorage, Storage, run_in_interrupt, run_slowly, storage_after_restart,
};
use smartcoaster_core::storage::settings::accessor::{FlashSettingsAccessor, initialise_settings};
use smartcoaster_core::storage::settings::{SettingsAccessor, SettingsAccessorId};
use smartcoaster_test_macros::req;

static STORAGE: SharedStorage = SharedStorage::new(Storage::new());

/// On the coaster, the LED and weighing tasks run in an interrupt on the same core as the storage task. As long as one of
/// them has something to do, the storage task stands still. If they keep waking each other while they wait for the
/// storage, it never carries on, and the coaster hangs.
#[test]
#[req("NVM-02", "NVM-05")]
fn tasks_of_a_higher_priority_do_not_keep_the_storage_task_from_running() {
    run_slowly(async {
        *STORAGE.lock().await = storage_after_restart(&RamFlash::new()).await;
        initialise_settings(&STORAGE).await;

        let _in_use = STORAGE.lock().await;
        let settings = FlashSettingsAccessor;
        let leds = settings.get_setting(SettingsAccessorId::SystemLedBrightness);
        let scale = settings.get_setting(SettingsAccessorId::WeighingSystemTareOffset);
        let done = run_in_interrupt(leds, scale);
        assert_eq!(
            done,
            (Some(None), Some(None)),
            "settings can be read while the storage is in use"
        );
    });
}
