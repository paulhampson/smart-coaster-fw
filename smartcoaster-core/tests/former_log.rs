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

//! CT-STO, in part: the records in the log of firmware up to v2026.1.0 are moved to the larger log. NVM-01, NVM-02.

mod common;

use common::{RamFlash, SECTOR_SIZE, SharedStorage, Storage, run_slowly};
use embassy_futures::join::join;
use embassy_futures::yield_now;
use smartcoaster_core::storage::StoredDataValue;
use smartcoaster_core::storage::historical::DATA_BUFFER_SIZE;
use smartcoaster_core::storage::historical::manager::move_former_log;
use smartcoaster_core::storage::storage_manager::{StorageManager, StoredLogConfig};
use smartcoaster_test_macros::req;
use std::cell::Cell;
use std::ops::Range;

/// Of the size of the records on the coaster
const RECORD_SIZE: usize = 40;
const SECTOR_RECORDS: u32 = 85;

const SECTOR: u32 = SECTOR_SIZE as u32;
/// Smaller than on the coaster, so that losing the power at each step does not take long
const LOG_SECTORS: u32 = 12;
const FORMER_SECTORS: u32 = 3;
const LOG: StoredLogConfig = config(0..LOG_SECTORS * SECTOR);
const FORMER: StoredLogConfig =
    config(LOG_SECTORS * SECTOR..(LOG_SECTORS + FORMER_SECTORS) * SECTOR);
const SETTINGS: Range<u32> = FORMER.storage_range.end..FORMER.storage_range.end + 2 * SECTOR;

const fn config(storage_range: Range<u32>) -> StoredLogConfig {
    StoredLogConfig {
        storage_range,
        allow_overwrite_old: true,
    }
}

async fn start(flash: &RamFlash) -> SharedStorage {
    let mut storage = Storage::new();
    storage.initialise(flash.clone(), SETTINGS).await;
    SharedStorage::new(storage)
}

fn record(n: u32) -> [u8; RECORD_SIZE] {
    core::array::from_fn(|i| (n >> (8 * (i % 4))) as u8 ^ i as u8)
}

async fn write(flash: &RamFlash, log: &StoredLogConfig, numbers: Range<u32>) {
    let storage = start(flash).await;
    for n in numbers {
        let written = storage.lock().await.write_log_data(log, &record(n)).await;
        written.unwrap();
    }
}

async fn read(flash: &RamFlash, log: &StoredLogConfig) -> Vec<u32> {
    let mut buffer = vec![[0; DATA_BUFFER_SIZE]; 2000];
    let storage = start(flash).await;
    let count = storage
        .lock()
        .await
        .get_log_items(log, 0, buffer.len(), &mut buffer)
        .await
        .unwrap();
    let numbers = buffer[..count].iter().map(|bytes| {
        let n = u32::from_le_bytes([bytes[0], bytes[1] ^ 1, bytes[2] ^ 2, bytes[3] ^ 3]);
        assert_eq!(bytes[..RECORD_SIZE], record(n), "a damaged record");
        n
    });
    numbers.collect()
}

async fn move_records(flash: &RamFlash) -> bool {
    move_former_log(&start(flash).await, &FORMER, &LOG)
        .await
        .is_ok()
}

/// A coaster with older firmware, which has written this many records and one setting.
async fn older_coaster(records: u32) -> RamFlash {
    let flash = RamFlash::with_size(SETTINGS.end);
    let storage = start(&flash).await;
    let saved = storage
        .lock()
        .await
        .save_key_value_pair(1, StoredDataValue::Float(0.04))
        .await;
    saved.unwrap();
    write(&flash, &FORMER, 0..records).await;
    flash
}

/// What the older firmware's log still has
async fn kept(flash: &RamFlash) -> Vec<u32> {
    read(flash, &FORMER).await
}

#[track_caller]
fn assert_same(actual: Vec<u32>, expected: &[u32], what: &str) {
    assert!(
        actual == expected,
        "{what}: {} records, {:?} to {:?}, and not {}, {:?} to {:?}",
        actual.len(),
        actual.first(),
        actual.last(),
        expected.len(),
        expected.first(),
        expected.last()
    );
}

/// None, some, just full, and full with the newest record in each sector
const CASES: [u32; 6] = [0, 10, 255, 256, 400, 500];

#[test]
#[req("NVM-01", "NVM-02")]
fn records_are_moved_after_an_update() {
    run_slowly(async {
        for count in CASES {
            let flash = older_coaster(count).await;
            let expected = kept(&flash).await;
            assert!(move_records(&flash).await);
            let what = format!("after {count}");
            assert_same(read(&flash, &LOG).await, &expected, &what);
            assert_same(read(&flash, &FORMER).await, &[], &what);
            let storage = start(&flash).await;
            let setting = storage.lock().await.read_key_value_pair(1).await;
            assert_eq!(setting.unwrap(), Some(StoredDataValue::Float(0.04)));

            // The next start has nothing to move, and the log goes on from there
            let erases = flash.erases();
            assert!(move_records(&flash).await);
            assert_eq!(flash.erases(), erases);
            write(&flash, &LOG, 1000..1001).await;
            let expected = [expected, vec![1000]].concat();
            assert_same(read(&flash, &LOG).await, &expected, &what);
        }
    });
}

#[test]
#[req("NVM-02")]
fn records_are_moved_when_the_power_is_lost_on_the_way() {
    run_slowly(async {
        // Every step of a small log, and many of a full one
        for (count, stride) in [(10, 1), (400, 13)] {
            let old = older_coaster(count).await;
            let expected = kept(&old).await;
            for steps in (0..).step_by(stride) {
                let flash = old.copy();
                flash.lose_power_after(steps);
                move_records(&flash).await;
                let lost = flash.restore_power();

                let what = format!("{count} records, {steps} steps");
                assert!(move_records(&flash).await, "{what}");
                assert_same(read(&flash, &LOG).await, &expected, &what);
                assert_same(read(&flash, &FORMER).await, &[], &what);
                if !lost {
                    break;
                }
            }
        }
    });
}

/// The screen and the LEDs need the storage at start-up, to see whether it is ready.
#[test]
#[req("NVM-02", "NVM-05")]
fn the_storage_can_be_used_while_records_are_moved() {
    run_slowly(async {
        let flash = older_coaster(400).await;
        let storage = start(&flash).await;
        let moving = Cell::new(true);
        let move_all = async {
            move_former_log(&storage, &FORMER, &LOG).await.unwrap();
            moving.set(false);
        };
        let other_task = async {
            let mut uses = 0;
            while moving.get() {
                yield_now().await;
                drop(storage.lock().await);
                uses += 1;
            }
            uses
        };
        let ((), uses) = join(move_all, other_task).await;
        // Once for every few records
        assert!(uses > 30, "used {uses} times");
    });
}

#[test]
#[req("NVM-02")]
fn records_are_added_after_going_back_to_older_firmware_for_a_while() {
    run_slowly(async {
        let flash = older_coaster(100).await;
        assert!(move_records(&flash).await);
        write(&flash, &LOG, 100..200).await;
        // The older firmware
        write(&flash, &FORMER, 200..230).await;
        assert!(move_records(&flash).await);
        let expected: Vec<_> = (0..230).collect();
        assert_same(read(&flash, &LOG).await, &expected, "after both");
    });
}

#[test]
#[req("NVM-02")]
fn whatever_was_in_the_place_of_the_new_log_is_erased() {
    run_slowly(async {
        let flash = older_coaster(10).await;
        // Zeros are neither erased flash nor a log
        {
            use embedded_storage_async::nor_flash::NorFlash;
            let mut flash = flash.clone();
            flash.write(3 * SECTOR + 100, &[0; 5000]).await.unwrap();
        }
        assert!(move_records(&flash).await);
        let expected: Vec<_> = (0..1000).collect();
        write(&flash, &LOG, 10..1000).await;
        assert_same(read(&flash, &LOG).await, &expected, "after writing");
    });
}

const _: () = assert!(500 > FORMER_SECTORS * SECTOR_RECORDS);
