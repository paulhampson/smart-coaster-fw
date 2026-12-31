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

//! CT-STO, in part: settings that change while the storage task clears the log, or moves the records of older firmware.
//! NVM-01, NVM-05, SET-10.
//!
//! One test only, because the settings can be started only once in a program.

mod common;

use chrono::NaiveTime;
use common::{RamFlash, SECTOR_SIZE, SharedStorage, Storage, run_slowly, wait_ms};
use embassy_futures::join::join;
use smartcoaster_core::storage::StoredDataValue;
use smartcoaster_core::storage::historical::accessor::HistoricalLogAccessor;
use smartcoaster_core::storage::historical::manager::{move_former_log, process_log_queues};
use smartcoaster_core::storage::settings::accessor::{
    FlashSettingsAccessor, initialise_settings, process_save_queue,
};
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessor, SettingsAccessorId};
use smartcoaster_core::storage::storage_manager::{StorageManager, StoredLogConfig};
use smartcoaster_test_macros::req;
use std::cell::Cell;
use std::ops::Range;

static STORAGE: SharedStorage = SharedStorage::new(Storage::new());

const SECTOR: u32 = SECTOR_SIZE as u32;
const LOG: StoredLogConfig = config(0..60 * SECTOR);
const FORMER: StoredLogConfig = config(60 * SECTOR..68 * SECTOR);
const SETTINGS: Range<u32> = 68 * SECTOR..70 * SECTOR;

const fn config(storage_range: Range<u32>) -> StoredLogConfig {
    StoredLogConfig {
        storage_range,
        allow_overwrite_old: true,
    }
}

async fn fill(log: &StoredLogConfig) {
    let records = log.storage_range.len() / SECTOR_SIZE * 85;
    for n in 0..records {
        let mut storage = STORAGE.lock().await;
        storage.write_log_data(log, &[n as u8; 40]).await.unwrap();
    }
}

/// Every setting with its key and a value. Another `n` gives other values.
fn values(n: u8) -> [(SettingsAccessorId, u16, SettingValue); 12] {
    use SettingsAccessorId::*;
    use StoredDataValue::{Float, SmallUInt, Time, UInt};
    let time = NaiveTime::from_hms_opt(n.into(), 30, 0).unwrap();
    [
        (WeighingSystemBitsToDiscard, 4, SmallUInt(n)),
        (WeighingSystemTareOffset, 0, Float(n.into())),
        (WeighingSystemCalibrationGradient, 1, Float(n.into())),
        (SystemLedBrightness, 2, SmallUInt(n)),
        (SystemDisplayBrightness, 3, SmallUInt(n)),
        (MonitoringTargetType, 5, SmallUInt(n % 2)),
        (MonitoringTargetDaily, 6, UInt(n.into())),
        (DisplayTimeoutMinutes, 7, SmallUInt(n)),
        (MonitoringDailyTargetTime, 8, Time(time)),
        (MonitoringTargetHourly, 9, UInt(n.into())),
        (MonitoringDisplayIndex, 10, SmallUInt(n)),
        (EmptyCoasterLimitGrams, 11, UInt(n.into())),
    ]
}

/// Changes every setting a few times while the storage task does `work`. Each change must count at once, and the last ones
/// must be there after a restart.
async fn change_during(work: impl Future<Output = ()>, flash: &RamFlash, first: u8) {
    let settings = FlashSettingsAccessor;
    let busy = Cell::new(true);
    let work = async {
        work.await;
        busy.set(false);
    };
    let user = async {
        wait_ms(5).await;
        for n in first..first + 3 {
            for (id, _, value) in values(n) {
                let saved = settings.save_setting(id, value).await;
                assert!(saved.is_ok(), "{id:?} is refused: {saved:?}");
                assert_eq!(settings.get_setting(id).await, Some(value), "{id:?}");
            }
            wait_ms(5).await;
        }
        assert!(busy.get(), "the storage task was done too soon");
    };
    join(work, user).await;
    process_save_queue(&STORAGE).await;

    let mut restarted = Storage::new();
    restarted.initialise(flash.clone(), SETTINGS).await;
    for (id, key, value) in values(first + 2) {
        let stored = restarted.read_key_value_pair(key).await.unwrap();
        assert_eq!(stored, Some(value), "{id:?} after a restart");
        assert_eq!(settings.get_setting(id).await, Some(value), "{id:?}");
    }
}

#[test]
#[req("NVM-01", "NVM-05", "SET-10")]
fn no_change_of_a_setting_is_lost_while_the_log_is_busy() {
    run_slowly(async {
        let flash = RamFlash::with_size(SETTINGS.end);
        STORAGE
            .lock()
            .await
            .initialise(flash.clone(), SETTINGS)
            .await;
        initialise_settings(&STORAGE).await;

        fill(&LOG).await;
        HistoricalLogAccessor::new(LOG).clear_log().await;
        change_during(process_log_queues(&STORAGE), &flash, 1).await;

        fill(&FORMER).await;
        let move_records = async {
            let moved = move_former_log(&STORAGE, &FORMER, &LOG).await;
            moved.unwrap();
        };
        change_during(move_records, &flash, 10).await;
    });
}
