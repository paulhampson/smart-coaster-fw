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

//! CT-STO, in part: tasks save and read settings while the storage task writes one to flash. NVM-01, NVM-05.
//!
//! The settings are shared through a `static`, so this file has only one test.

mod common;

use common::{
    RamFlash, SharedStorage, Storage, run_in_interrupt, run_slowly, storage_after_restart,
};
use embassy_futures::poll_once;
use smartcoaster_core::storage::settings::accessor::{
    FlashSettingsAccessor, initialise_settings, is_save_waiting, process_save_queue,
};
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessor, SettingsAccessorId};
use smartcoaster_core::storage::storage_manager::StorageManager;
use smartcoaster_test_macros::req;
use std::pin::pin;

static STORAGE: SharedStorage = SharedStorage::new(Storage::new());

const LED_BRIGHTNESS: SettingsAccessorId = SettingsAccessorId::SystemLedBrightness;
const NOISE: SettingsAccessorId = SettingsAccessorId::WeighingSystemBitsToDiscard;

/// On the coaster, the LED and weighing tasks run in an interrupt on the same core as the storage task. If they keep waking
/// each other while a setting is being written, the write never ends, and the coaster hangs.
#[test]
#[req("NVM-01", "NVM-05")]
fn two_tasks_save_settings_while_another_save_is_written() {
    run_slowly(async {
        let flash = RamFlash::new();
        *STORAGE.lock().await = storage_after_restart(&flash).await;
        initialise_settings(&STORAGE).await;
        let settings = FlashSettingsAccessor;
        let value = SettingValue::SmallUInt;
        settings
            .save_setting(LED_BRIGHTNESS, value(1))
            .await
            .unwrap();

        // The storage task is in the middle of writing it
        let in_use = STORAGE.lock().await;
        let mut write = pin!(process_save_queue(&STORAGE));
        assert!(poll_once(write.as_mut()).is_pending());

        let leds = async {
            settings
                .save_setting(LED_BRIGHTNESS, value(2))
                .await
                .unwrap();
            settings.get_setting(LED_BRIGHTNESS).await
        };
        let scale = async {
            settings.save_setting(NOISE, value(3)).await.unwrap();
            settings.get_setting(NOISE).await
        };
        let (leds, scale) = run_in_interrupt(leds, scale);
        assert_eq!(leds, Some(Some(value(2))));
        assert_eq!(scale, Some(Some(value(3))));

        drop(in_use);
        write.await;
        assert!(!is_save_waiting().await);
        let mut restarted = storage_after_restart(&flash).await;
        for (id, key, last) in [(LED_BRIGHTNESS, 2, value(2)), (NOISE, 4, value(3))] {
            assert_eq!(settings.get_setting(id).await, Some(last), "{id:?}");
            let stored = restarted.read_key_value_pair(key).await.unwrap();
            assert_eq!(stored, Some(last), "{id:?} after a restart");
        }

        // A write that fails brings the old value back, and it is not waiting any more
        settings.save_setting(NOISE, value(4)).await.unwrap();
        let in_use = STORAGE.lock().await;
        let mut write = pin!(process_save_queue(&STORAGE));
        assert!(poll_once(write.as_mut()).is_pending());
        let meanwhile = run_in_interrupt(is_save_waiting(), settings.get_setting(NOISE));
        assert_eq!(meanwhile, (Some(true), Some(Some(value(4)))));
        flash.fail_next_write();
        drop(in_use);
        write.await;
        assert!(!is_save_waiting().await);
        assert_eq!(settings.get_setting(NOISE).await, Some(value(3)));
    });
}
