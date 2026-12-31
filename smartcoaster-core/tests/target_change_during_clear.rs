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

//! CT-MON, in part: a target that changes while the log is cleared, with the settings as on the coaster. SET-10, TGT-01.
//!
//! One test only, because the settings can be started only once in a program.

mod common;

use chrono::NaiveDate;
use common::drink_monitor::{
    APPLICATION, NOTICED_MS, STORAGE, Scale, Sent, assert_last, clean_start, log_config,
    run_monitor_with_storage,
};
use common::{RamFlash, SECTOR_SIZE, run_slowly, wait_ms, with_pauses};
use smartcoaster_core::application::messaging::ApplicationMessage;
use smartcoaster_core::drink_monitor::messaging::DrinkMonitoringUpdate as Update;
use smartcoaster_core::storage::historical::manager::process_log_queues;
use smartcoaster_core::storage::settings::accessor::{
    FlashSettingsAccessor, initialise_settings, process_save_queue,
};
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessor, SettingsAccessorId};
use smartcoaster_core::storage::storage_manager::StorageManager;
use smartcoaster_test_macros::req;
use std::cell::Cell;

#[test]
#[req("SET-10", "TGT-01")]
fn a_target_changed_during_a_clear_stays_after_a_switch_of_the_type() {
    let (scale, sent) = (Scale(Cell::new(Ok(0.0))), Sent::default());
    let pause_ms = Cell::new(1);
    run_slowly(async {
        let flash = RamFlash::new();
        let date = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        clean_start(&flash, date.and_hms_opt(10, 0, 0).unwrap()).await;
        // Something in every sector, so that each has to be erased
        for _ in 0..log_config().storage_range.len() / SECTOR_SIZE * 100 {
            let mut storage = STORAGE.lock().await;
            storage
                .write_log_data(&log_config(), &[0; 40])
                .await
                .unwrap();
        }
        let storage_task = async {
            initialise_settings(&STORAGE).await;
            loop {
                wait_ms(200).await;
                process_save_queue(&STORAGE).await;
                process_log_queues(&STORAGE).await;
            }
        };
        let storage_task = with_pauses(&pause_ms, storage_task);

        let script = async {
            let settings = FlashSettingsAccessor;
            let change = async |id, value| {
                settings.save_setting(id, value).await.unwrap();
                wait_ms(NOTICED_MS / 4).await;
            };
            let target = SettingsAccessorId::MonitoringTargetDaily;
            let target_type = SettingsAccessorId::MonitoringTargetType;
            wait_ms(5000).await;
            change(target_type, SettingValue::SmallUInt(0)).await;
            change(target, SettingValue::UInt(2000)).await;

            let erased = flash.erases();
            pause_ms.set(1000);
            let clear = ApplicationMessage::ClearHistoricalConsumptionLog;
            APPLICATION.publisher().unwrap().publish(clear).await;
            while flash.erases() == erased {
                wait_ms(1).await;
            }
            change(target, SettingValue::UInt(3000)).await;
            change(target_type, SettingValue::SmallUInt(1)).await;
            sent.take();
            change(target_type, SettingValue::SmallUInt(0)).await;
            let sectors = log_config().storage_range.len() / SECTOR_SIZE;
            assert!(flash.erases() < erased + sectors, "the clear was over");
            assert_last(&sent.take(), Update::TargetConsumption(3000.0));

            pause_ms.set(1);
            wait_ms(NOTICED_MS).await;
            assert_eq!(
                settings.get_setting(target).await,
                Some(SettingValue::UInt(3000))
            );
        };
        let settings = FlashSettingsAccessor;
        run_monitor_with_storage(&scale, settings, &sent, 0, storage_task, script).await;
    });
}
