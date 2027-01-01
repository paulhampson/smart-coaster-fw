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

//! CT-STO, in part: the storage task writes what is waiting before it starts update mode. BOOT-09.
//!
//! One test only, because the settings and the request are shared through a `static`.

mod common;

use common::screens::date_time;
use common::{RamFlash, SECTOR_SIZE, SharedStorage, Storage, run_slowly};
use core::cell::Cell;
use core::ops::Range;
use smartcoaster_core::rtc::signal::RTC_TIME_UPDATE;
use smartcoaster_core::storage::StoredDataValue;
use smartcoaster_core::storage::error_log::store::load_error_log;
use smartcoaster_core::storage::error_log::{ErrorKind, SharedErrorLog};
use smartcoaster_core::storage::historical::DATA_BUFFER_SIZE;
use smartcoaster_core::storage::historical::accessor::HistoricalLogAccessor;
use smartcoaster_core::storage::settings::accessor::{
    FlashSettingsAccessor, initialise_settings, is_save_waiting,
};
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessor, SettingsAccessorId};
use smartcoaster_core::storage::storage_manager::{StorageManager, StoredLogConfig};
use smartcoaster_core::storage::storage_task::{UPDATE_MODE_REQUEST, process_waiting};
use smartcoaster_test_macros::req;

/// Where the brightness of the LEDs and of the display is among the settings
const BRIGHTNESS_KEY: u16 = 2;
const DISPLAY_BRIGHTNESS_KEY: u16 = 3;
const SETTINGS: Range<u32> = 0..2 * SECTOR_SIZE as u32;
const ERRORS: Range<u32> = SETTINGS.end..SETTINGS.end + 4 * SECTOR_SIZE as u32;
const LOG: Range<u32> = ERRORS.end..ERRORS.end + 4 * SECTOR_SIZE as u32;

fn log_config() -> StoredLogConfig {
    StoredLogConfig {
        storage_range: LOG,
        allow_overwrite_old: true,
    }
}

/// How many drinks and which brightness a coaster finds that starts with this flash.
async fn after_a_restart(flash: &RamFlash) -> (usize, Option<SettingValue>) {
    let mut storage = Storage::new();
    storage.initialise(flash.copy(), SETTINGS).await;
    let mut drinks = [[0; DATA_BUFFER_SIZE]; 10];
    let config = log_config();
    let count = storage.get_log_items(&config, 0, 10, &mut drinks);
    let count = count.await.unwrap();
    (
        count,
        storage.read_key_value_pair(BRIGHTNESS_KEY).await.unwrap(),
    )
}

#[test]
#[req("BOOT-09")]
fn what_is_waiting_is_written_before_update_mode_starts() {
    run_slowly(async {
        let flash = RamFlash::with_size(LOG.end);
        let storage = SharedStorage::new(Storage::new());
        storage
            .lock()
            .await
            .initialise(flash.clone(), SETTINGS)
            .await;
        initialise_settings(&storage).await;
        let errors = SharedErrorLog::new();
        load_error_log(&storage, &ERRORS, &errors).await;
        RTC_TIME_UPDATE.sender().send(date_time());
        let mut log = HistoricalLogAccessor::new(log_config());
        let mut change = async |brightness| {
            let value = SettingValue::SmallUInt(brightness);
            let id = SettingsAccessorId::SystemLedBrightness;
            FlashSettingsAccessor.save_setting(id, value).await.unwrap();
            log.log_simple_data(StoredDataValue::UInt(250)).await;
            errors.happen(ErrorKind::ClockNotSet);
        };
        let starts = Cell::new(0);
        let written = Cell::new(Vec::new());
        let run = async |result: Result<(), ()>| {
            let start = || {
                starts.set(starts.get() + 1);
                written.set(flash.contents());
                result
            };
            process_waiting(&storage, &ERRORS, &errors, start).await;
        };

        change(1).await;
        run(Ok(())).await;
        assert_eq!(starts.get(), 0, "nobody asked for it");
        assert!(!is_save_waiting().await);

        change(2).await;
        UPDATE_MODE_REQUEST.signal(());
        run(Ok(())).await;
        assert_eq!(starts.get(), 1);
        let written = written.take();
        assert!(written == flash.contents(), "something was written later");
        let expected = (2, Some(SettingValue::SmallUInt(2)));
        assert_eq!(after_a_restart(&flash).await, expected);

        run(Ok(())).await;
        assert_eq!(starts.get(), 1, "it was asked for once");
        let logged = || {
            errors.with(|log| {
                log.newest_first()
                    .map(|error| error.kind)
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(logged(), [Some(ErrorKind::ClockNotSet)]);

        // The coaster carries on, and says so
        UPDATE_MODE_REQUEST.signal(());
        run(Err(())).await;
        assert_eq!(starts.get(), 2);
        let after = [ErrorKind::SettingNotSaved, ErrorKind::ClockNotSet].map(Some);
        assert_eq!(logged(), after);
        run(Ok(())).await;
        assert_eq!(starts.get(), 2);

        // Only the write that fails is lost, not what waits behind it
        let save = async |id, value| {
            let value = SettingValue::SmallUInt(value);
            FlashSettingsAccessor.save_setting(id, value).await.unwrap();
        };
        save(SettingsAccessorId::SystemLedBrightness, 3).await;
        save(SettingsAccessorId::SystemDisplayBrightness, 9).await;
        for _ in 0..2 {
            log.log_simple_data(StoredDataValue::UInt(250)).await;
        }
        flash.fail_next_write();
        UPDATE_MODE_REQUEST.signal(());
        run(Ok(())).await;
        assert!(flash.has_failed_write());
        assert_eq!(starts.get(), 3);
        let expected = (4, Some(SettingValue::SmallUInt(2)));
        assert_eq!(after_a_restart(&flash).await, expected);
        let mut storage = storage.lock().await;
        let display = storage.read_key_value_pair(DISPLAY_BRIGHTNESS_KEY).await;
        assert_eq!(display.unwrap(), Some(SettingValue::SmallUInt(9)));
        drop(storage);

        for _ in 0..3 {
            log.log_simple_data(StoredDataValue::UInt(250)).await;
        }
        flash.fail_next_write();
        UPDATE_MODE_REQUEST.signal(());
        run(Ok(())).await;
        assert!(flash.has_failed_write());
        assert_eq!(starts.get(), 4);
        assert_eq!(after_a_restart(&flash).await.0, 4 + 2);
    });
}
