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

//! CT-STO, in part: settings on a fake flash. NVM-01, WGH-04, DSP-08.
//!
//! One test only, because the settings are shared through a `static`.

mod common;

use chrono::NaiveTime;
use common::{
    RamFlash, SETTINGS_RANGE, SharedStorage, Storage, run_slowly, storage_after_restart, wait_ms,
};
use embassy_futures::select::{Either, select};
use smartcoaster_core::storage::StoredDataValue;
use smartcoaster_core::storage::settings::accessor::{
    FlashSettingsAccessor, initialise_settings, process_save_queue,
};
use smartcoaster_core::storage::settings::messaging::{
    SETTINGS_CHANNEL, SettingData, SettingsMessage,
};
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessor, SettingsAccessorId};
use smartcoaster_core::storage::storage_manager::StorageManager;
use smartcoaster_test_macros::req;

static STORAGE: SharedStorage = SharedStorage::new(Storage::new());

/// Every setting with the key it has in the flash of coasters in use, and two values
fn settings() -> [(SettingsAccessorId, u16, SettingValue, SettingValue); 12] {
    use SettingsAccessorId::*;
    use StoredDataValue::{Float, SmallUInt, Time, UInt};
    let time = |hour| Time(NaiveTime::from_hms_opt(hour, 30, 0).unwrap());
    [
        (WeighingSystemTareOffset, 0, Float(1.5), Float(-2.5)),
        (WeighingSystemCalibrationGradient, 1, Float(2.5), Float(3.5)),
        (SystemLedBrightness, 2, SmallUInt(10), SmallUInt(20)),
        (SystemDisplayBrightness, 3, SmallUInt(11), SmallUInt(21)),
        (WeighingSystemBitsToDiscard, 4, SmallUInt(12), SmallUInt(22)),
        (MonitoringTargetType, 5, SmallUInt(0), SmallUInt(1)),
        (MonitoringTargetDaily, 6, UInt(2000), UInt(2500)),
        (DisplayTimeoutMinutes, 7, SmallUInt(5), SmallUInt(30)),
        (MonitoringDailyTargetTime, 8, time(18), time(20)),
        (MonitoringTargetHourly, 9, UInt(125), UInt(150)),
        (MonitoringDisplayIndex, 10, SmallUInt(1), SmallUInt(3)),
        (EmptyCoasterLimitGrams, 11, UInt(10), UInt(999)),
    ]
}

const UNSET: SettingsAccessorId = SettingsAccessorId::MonitoringDisplayIndex;

#[test]
#[req("NVM-01", "WGH-04", "DSP-08")]
fn settings_survive_a_restart() {
    run_slowly(async {
        let flash = RamFlash::new();
        let accessor = FlashSettingsAccessor;

        // A coaster in use, with all settings but one in flash
        let mut earlier = storage_after_restart(&flash).await;
        for (id, key, value, _) in settings() {
            if id != UNSET {
                earlier.save_key_value_pair(key, value).await.unwrap();
            }
        }

        // Reading a setting waits until the storage and the settings are ready
        let start_up = async {
            wait_ms(1000).await;
            STORAGE
                .lock()
                .await
                .initialise(flash.clone(), SETTINGS_RANGE)
                .await;
            wait_ms(1000).await;
        };
        let read = accessor.get_setting(SettingsAccessorId::SystemLedBrightness);
        assert!(matches!(select(read, start_up).await, Either::Second(())));
        initialise_settings(&STORAGE).await;

        for (id, _, value, _) in settings() {
            let expected = (id != UNSET).then_some(value);
            assert_eq!(accessor.get_setting(id).await, expected, "{id:?}");
        }

        // A change is announced at once, and reaches the flash when the storage task runs
        let mut changes = SETTINGS_CHANNEL.subscriber().unwrap();
        for (setting_id, key, _, value) in settings() {
            accessor.save_setting(setting_id, value).await.unwrap();
            let SettingsMessage::Change(change) = changes.try_next_message_pure().unwrap();
            assert_eq!(change, SettingData { setting_id, value });

            process_save_queue(&STORAGE).await;
            assert_eq!(accessor.get_setting(setting_id).await, Some(value));
            let mut restarted = storage_after_restart(&flash).await;
            assert_eq!(
                restarted.read_key_value_pair(key).await.unwrap(),
                Some(value),
                "{setting_id:?}"
            );
        }

        // However many changes there are before the storage task runs, the last one counts
        let save = |value| accessor.save_setting(UNSET, SettingValue::SmallUInt(value));
        for value in 0..=4 {
            save(value).await.unwrap();
        }
        process_save_queue(&STORAGE).await;
        let last = Some(SettingValue::SmallUInt(4));
        assert_eq!(accessor.get_setting(UNSET).await, last);
        let mut restarted = storage_after_restart(&flash).await;
        assert_eq!(restarted.read_key_value_pair(10).await.unwrap(), last);
        save(5).await.unwrap();
        process_save_queue(&STORAGE).await;

        // If the flash cannot be written, that change is lost. The old value is kept, and later changes are saved
        flash.set_writes_fail(true);
        save(6).await.unwrap();
        process_save_queue(&STORAGE).await;
        let kept = Some(SettingValue::SmallUInt(5));
        assert_eq!(accessor.get_setting(UNSET).await, kept);
        flash.set_writes_fail(false);
        save(7).await.unwrap();
        process_save_queue(&STORAGE).await;
        let mut restarted = storage_after_restart(&flash).await;
        for (id, key, _, value) in settings() {
            let expected = if id == UNSET {
                SettingValue::SmallUInt(7)
            } else {
                value
            };
            let stored = restarted.read_key_value_pair(key).await.unwrap();
            assert_eq!(stored, Some(expected), "{id:?}");
        }
    });
}
