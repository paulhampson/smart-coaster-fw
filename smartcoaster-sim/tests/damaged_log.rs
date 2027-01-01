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

//! SIM-CLI, in part: `log dump` with a damaged entry in the log.

#[allow(dead_code, reason = "only the flash is used")]
#[path = "../src/hardware.rs"]
mod hardware;

use chrono::NaiveTime;
use core::pin::pin;
use core::task::{Context, Poll, Waker};
use hardware::Flash;
use smartcoaster_core::drink_monitor::log_data::DrinkMonitorLogData;
use smartcoaster_core::hmi::screens::settings_menu::monitoring_options::MonitoringTargetPeriodOptions::Daily;
use smartcoaster_core::storage::historical::LogEncodeDecode;
use smartcoaster_core::storage::layout;
use smartcoaster_core::storage::storage_manager::{
    StorageManager, StorageManagerSequentialStorage, StoredLogConfig,
};
use smartcoaster_core::test_cli::{Reply, parse_reply};
use smartcoaster_sim::Coaster;
use smartcoaster_test_macros::req;
use std::path::Path;
use std::time::{Duration, Instant};

/// Flash with an entry for each of these drinks in the log. The time is 07:00 on 14 March 2026.
fn flash_with(drinks: &[f32]) -> Vec<u8> {
    let flash = Flash::new(Vec::new(), layout::PARTITION.len());
    let log = StoredLogConfig {
        storage_range: layout::CONSUMPTION_LOG,
        allow_overwrite_old: true,
    };
    let write = async {
        let mut storage = StorageManagerSequentialStorage::new();
        storage.initialise(flash.clone(), layout::SETTINGS).await;
        for drink in drinks {
            let mut entry = [0; 64];
            entry[..5].copy_from_slice(&[0xEA, 0x07, 3, 14, 7]);
            let record = DrinkMonitorLogData::new(0.0, 0, Daily, 0.0, NaiveTime::MIN, *drink);
            let length = 10 + record.encode(&mut entry[10..]).unwrap();
            let written = storage.write_log_data(&log, &entry[..length]);
            written.await.unwrap();
        }
    };
    // Flash in memory never has to wait
    let mut context = Context::from_waker(Waker::noop());
    assert_eq!(pin!(write).poll(&mut context), Poll::Ready(()));
    flash.contents()
}

#[test]
#[req("NVM-02")]
fn log_dump_skips_a_damaged_entry_and_then_gives_an_error() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("coasters/damaged-log");
    let flash = flash_with(&[10.0, f32::NAN, 20.0]);
    let program = env!("CARGO_BIN_EXE_smartcoaster-sim");
    let mut coaster = Coaster::start_with_flash(program, &folder, &flash);

    // `send` leaves out the data of a command that fails
    coaster.commands.write("900 log dump 100\n").unwrap();
    let mut drinks = Vec::new();
    let started = Instant::now();
    let reason = loop {
        assert!(started.elapsed() < Duration::from_secs(60), "no reply");
        let Some(line) = coaster.commands.line().unwrap() else {
            continue;
        };
        match parse_reply(&line).unwrap() {
            (900, Reply::Data(data)) => drinks.push(data.split(' ').nth(1).unwrap().to_owned()),
            (900, Reply::Failed(reason)) => break reason.to_owned(),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(reason, "storage");
    // The coaster may have logged entries of its own since, without a drink
    drinks.retain(|drink| drink != "drink=0.0");
    assert_eq!(drinks, ["drink=10.0", "drink=20.0"]);
}
