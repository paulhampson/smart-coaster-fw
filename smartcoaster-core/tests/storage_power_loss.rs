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

//! CT-STO, in part: the power is lost at every step of each flash write and erase in turn. NVM-01, NVM-02, NVM-04,
//! SET-10, WGH-04, DSP-08.
//!
//! After each, the storage is started again from what is in the flash.

mod common;

use common::{LOG_RANGE, RamFlash, run_slowly, storage_after_restart};
use smartcoaster_core::storage::StoredDataValue;
use smartcoaster_core::storage::historical::DATA_BUFFER_SIZE;
use smartcoaster_core::storage::storage_manager::{LogRecord, StorageManager, StoredLogConfig};
use smartcoaster_test_macros::req;
use std::ops::ControlFlow;

const LOG: StoredLogConfig = StoredLogConfig {
    storage_range: LOG_RANGE,
    allow_overwrite_old: true,
};

/// The size of the entries on the coaster
const ENTRY_SIZE: usize = 40;
/// How many of them fit in a sector, and in the log
const SECTOR_ENTRIES: u32 = 85;
const LOG_ENTRIES: u32 = 8 * SECTOR_ENTRIES;

/// Does `operation` with the power lost after 0 steps, then after 1, and so on, until it completes. Each time it starts
/// from a copy of `flash`, and `check` is given the flash with the power on again.
async fn lose_power_at_every_step(
    flash: &RamFlash,
    operation: impl AsyncFn(&RamFlash),
    check: impl AsyncFn(&RamFlash, usize),
) {
    for steps in 0.. {
        let flash = flash.copy();
        flash.lose_power_after(steps);
        operation(&flash).await;
        let lost = flash.restore_power();
        check(&flash, steps).await;
        if !lost {
            assert!(steps > 0, "nothing was written");
            return;
        }
    }
}

/// Every byte depends on the number, so that a half-written entry cannot be taken for a complete one
fn entry(n: u32) -> [u8; ENTRY_SIZE] {
    core::array::from_fn(|i| (n >> (8 * (i % 4))) as u8 ^ i as u8)
}

async fn add(flash: &RamFlash, n: u32) -> bool {
    let mut storage = storage_after_restart(flash).await;
    storage.write_log_data(&LOG, &entry(n)).await.is_ok()
}

/// The numbers of the entries in the log. Fails if one is damaged.
async fn entries(flash: &RamFlash) -> Vec<u32> {
    let mut buffer = vec![[0; DATA_BUFFER_SIZE]; LOG_ENTRIES as usize + 1];
    let mut storage = storage_after_restart(flash).await;
    let count = storage.get_log_items(&LOG, 0, buffer.len(), &mut buffer);
    let count = count.await.expect("the log cannot be read");
    let mut records = Vec::new();
    let read = async |record: &LogRecord| {
        records.push(*record.buffer());
        ControlFlow::Continue(())
    };
    storage.read_log(&LOG, read).await.unwrap();
    assert_eq!(records, buffer[..count], "the two ways to read differ");
    let numbers = buffer[..count].iter().map(|bytes| {
        let n = u32::from_le_bytes([bytes[0], bytes[1] ^ 1, bytes[2] ^ 2, bytes[3] ^ 3]);
        assert_eq!(bytes[..ENTRY_SIZE], entry(n), "damaged entry");
        n
    });
    numbers.collect()
}

async fn log_with(count: u32) -> RamFlash {
    let flash = RamFlash::new();
    for n in 0..count {
        assert!(add(&flash, n).await);
    }
    flash
}

/// Writes two entries to a log that has `count`, with the power lost at every step. The oldest entry left must be
/// number `first`, or number `first_after` once there was no room.
async fn check_log_writes(count: u32, first: u32, first_after: u32) {
    let operation = async |flash: &RamFlash| {
        let _ = add(flash, count).await && add(flash, count + 1).await;
    };
    let log = log_with(count).await;
    lose_power_at_every_step(&log, operation, async |flash, steps| {
        let kept = entries(flash).await;
        let end = kept.last().map_or(0, |last| last + 1);
        let start = kept.first().copied().unwrap_or(0);
        assert!(
            start == first || start == first_after,
            "{steps}: from {start}"
        );
        assert_eq!(kept, (start..end).collect::<Vec<_>>(), "{steps}");
        assert!((count..=count + 2).contains(&end), "{steps}: to {end}");

        // More can be added, and it survives another restart
        assert!(add(flash, end).await, "{steps}");
        assert!(add(flash, end + 1).await, "{steps}");
        assert!(entries(flash).await.ends_with(&[end, end + 1]), "{steps}");
    })
    .await;
}

#[test]
#[req("NVM-04")]
fn log_survives_power_loss_while_writing() {
    run_slowly(async {
        check_log_writes(0, 0, 0).await;
        check_log_writes(10, 0, 0).await;
        // The second entry goes into a new sector
        check_log_writes(SECTOR_ENTRIES - 1, 0, 0).await;
    });
}

#[test]
#[req("NVM-04")]
fn full_log_survives_power_loss_while_making_room() {
    run_slowly(async {
        // The second entry needs the oldest sector to be erased first
        let count = LOG_ENTRIES - 1;
        check_log_writes(count, 0, SECTOR_ENTRIES).await;

        let log = log_with(count).await;
        assert!(add(&log, count).await);
        assert_eq!(log.erases(), 0);
        assert!(add(&log, count + 1).await);
        assert_eq!(log.erases(), 1, "the case above did not erase a sector");
    });
}

#[test]
#[req("SET-10", "NVM-04")]
fn log_can_be_used_after_power_loss_while_clearing() {
    run_slowly(async {
        let count = LOG_ENTRIES - 10;
        let clear = async |flash: &RamFlash| {
            let mut storage = storage_after_restart(flash).await;
            let _ = storage.clear_log_data(&LOG).await;
        };
        let log = log_with(count).await;
        lose_power_at_every_step(&log, clear, async |flash, steps| {
            // The oldest go first. What is left has no gaps
            let kept = entries(flash).await;
            let start = count - kept.len() as u32;
            assert_eq!(kept, (start..count).collect::<Vec<_>>(), "{steps}");

            assert!(add(flash, count).await, "{steps}");
            assert_eq!(entries(flash).await.last(), Some(&count), "{steps}");
            clear(flash).await;
            assert_eq!(entries(flash).await, [], "{steps}");
        })
        .await;
    });
}

const SETTINGS: u16 = 11;
const CHANGED: u16 = 3;

fn value(n: u32) -> StoredDataValue {
    StoredDataValue::UInt(n)
}

async fn save(flash: &RamFlash, key: u16, n: u32) -> bool {
    let mut storage = storage_after_restart(flash).await;
    storage.save_key_value_pair(key, value(n)).await.is_ok()
}

/// All the settings, in order of their keys
async fn settings(flash: &RamFlash) -> Vec<Option<StoredDataValue>> {
    let mut storage = storage_after_restart(flash).await;
    let mut values = Vec::new();
    for key in 0..SETTINGS {
        let value = storage.read_key_value_pair(key).await;
        values.push(value.expect("a setting cannot be read"));
    }
    values
}

/// Saves one setting with the power lost at every step. The others must not change.
async fn check_settings_save(flash: &RamFlash) {
    const NEW: u32 = 9999;
    let before = settings(flash).await;
    let mut after = before.clone();
    after[CHANGED as usize] = Some(value(NEW));

    let operation = async |flash: &RamFlash| {
        save(flash, CHANGED, NEW).await;
    };
    lose_power_at_every_step(flash, operation, async |flash, steps| {
        let stored = settings(flash).await;
        assert!(stored == before || stored == after, "{steps}: {stored:?}");
        // It can be saved again, and survives another restart
        assert!(save(flash, CHANGED, NEW).await, "{steps}");
        assert_eq!(settings(flash).await, after, "{steps}");
    })
    .await;
}

#[test]
#[req("NVM-01", "WGH-04", "DSP-08")]
fn settings_survive_power_loss_while_saving() {
    run_slowly(async {
        let flash = RamFlash::new();
        check_settings_save(&flash).await;
        for key in 0..SETTINGS {
            assert!(save(&flash, key, key.into()).await);
        }
        check_settings_save(&flash).await;
    });
}

#[test]
#[req("NVM-01", "WGH-04", "DSP-08")]
fn settings_survive_years_of_changes_and_power_loss_while_making_room() {
    run_slowly(async {
        let flash = RamFlash::new();
        for key in 0..SETTINGS {
            assert!(save(&flash, key, key.into()).await);
        }
        let mut expected = settings(&flash).await;
        for n in 0..3000 {
            let (before, erases) = (flash.copy(), flash.erases());
            assert!(save(&flash, CHANGED, n).await);
            // The first two times that a sector is erased cover both sectors
            if flash.erases() != erases && flash.erases() <= 2 {
                check_settings_save(&before).await;
            }
        }
        assert!(flash.erases() > 2, "the settings did not fill up");
        expected[CHANGED as usize] = Some(value(2999));
        assert_eq!(settings(&flash).await, expected);
    });
}
