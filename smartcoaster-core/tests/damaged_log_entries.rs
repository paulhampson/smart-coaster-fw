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

//! CT-MON, in part: damaged entries in the history are left out, and the drink monitor goes on. MON-07, MON-08, NVM-02.
//!
//! One test only, because the log, the settings channel and the time are shared through `static`s.

mod common;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use common::drink_monitor::{
    NOTICED_MS, STORAGE, Scale, Sent, assert_last, clean_start, log_config, run_monitor,
};
use common::{MemorySettings, RamFlash, run_slowly, wait_ms};
use smartcoaster_core::drink_monitor::log_data::DrinkMonitorLogData;
use smartcoaster_core::drink_monitor::messaging::DrinkMonitoringUpdate as Update;
use smartcoaster_core::hmi::screens::settings_menu::monitoring_options::MonitoringTargetPeriodOptions;
use smartcoaster_core::storage::historical::accessor::HistoricalLogAccessor;
use smartcoaster_core::storage::historical::manager::process_log_queues;
use smartcoaster_core::storage::historical::{DATA_BUFFER_SIZE, LogEncodeDecode};
use smartcoaster_core::storage::storage_manager::StorageManager;
use smartcoaster_test_macros::req;
use std::cell::Cell;

/// Where things are in an entry
const MONTH: usize = 2;
const TARGET_MODE_TYPE: usize = 20;
const DRINK: usize = 36;

fn time(minute: u32) -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
    date.and_hms_opt(9, minute, 0).unwrap()
}

/// A drink with a day's total of 0, so that only the drinks themselves count
fn drink(amount: f32) -> DrinkMonitorLogData {
    let target = MonitoringTargetPeriodOptions::Daily;
    DrinkMonitorLogData::new(0.0, 0, target, 0.0, NaiveTime::default(), amount)
}

async fn log_drink(minute: u32, amount: f32) {
    let mut log = HistoricalLogAccessor::new(log_config());
    log.log_data(time(minute), drink(amount)).await;
    process_log_queues(&STORAGE).await;
}

/// Writes a drink of 500 ml that `damage` has changed
async fn log_damaged(minute: u32, damage: impl FnOnce(&mut [u8])) {
    let mut entry = [0; DATA_BUFFER_SIZE];
    entry[..10].copy_from_slice(&[0xEA, 0x07, 12, 30, 9, minute as u8, 0, 0, 0, 0]);
    let length = 10 + drink(500.0).encode(&mut entry[10..]).unwrap();
    damage(&mut entry);
    let mut storage = STORAGE.lock().await;
    let config = log_config();
    let written = storage.write_log_data(&config, &entry[..length]);
    written.await.unwrap();
}

#[test]
#[req("MON-07", "MON-08", "NVM-02")]
fn damaged_entries_are_left_out() {
    let nan = f32::NAN.to_le_bytes();
    type Damage<'a> = &'a dyn Fn(&mut [u8]);
    let damages: [(&str, Damage); 5] = [
        ("time", &|entry| entry[MONTH] = 13),
        ("unknown type", &|entry| entry[TARGET_MODE_TYPE] = 0xFF),
        ("wrong type", &|entry| entry[TARGET_MODE_TYPE] = 3),
        ("not a number", &|entry| {
            entry[DRINK..].iter_mut().zip(nan).for_each(|(b, n)| *b = n)
        }),
        ("everything", &|entry| entry.fill(0xA5)),
    ];
    for (name, damage) in damages {
        println!("damage: {name}");
        let scale = Scale(Cell::new(Ok(400.0)));
        let sent = Sent::default();
        run_slowly(async {
            clean_start(&RamFlash::new(), time(30)).await;
            // Also as the first entry of the log, where the search for the last hour looks
            log_damaged(9, damage).await;
            log_drink(10, 60.0).await;
            log_damaged(11, damage).await;
            log_drink(12, 40.0).await;
            log_damaged(13, damage).await;

            let script = async {
                wait_ms(5000).await;
                let updates = sent.take();
                assert_last(&updates, Update::TotalConsumed(100.0));
                assert_last(&updates, Update::LastHourConsumptionRate(100.0));

                // Drinks still count
                scale.0.set(Ok(0.0));
                wait_ms(NOTICED_MS).await;
                scale.0.set(Ok(350.0));
                wait_ms(NOTICED_MS).await;
                let updates = sent.take();
                assert_last(&updates, Update::TotalConsumed(150.0));
                assert_last(&updates, Update::LastHourConsumptionRate(150.0));

                // The last hour is read from the log again every minute
                wait_ms(60_000).await;
                assert_last(&sent.take(), Update::LastHourConsumptionRate(150.0));
            };
            run_monitor(&scale, &MemorySettings::default(), &sent, script).await;
        });
    }
}
