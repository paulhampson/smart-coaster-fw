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

//! CT-STO, in part: the power is lost while the log is cleared, and the next start finishes the clear. SET-10, NVM-02.
//!
//! Each test begins with `restart`, because the requests for the log are shared through a `static`.

mod common;

use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use common::{RamFlash, SECTOR_SIZE, SharedStorage, Storage, run_slowly};
use core::ops::{ControlFlow, Range};
use embassy_futures::join::join;
use embassy_futures::yield_now;
use embassy_sync::pubsub::PubSubChannel;
use smartcoaster_core::storage::StoredDataValue;
use smartcoaster_core::storage::historical::accessor::HistoricalLogAccessor;
use smartcoaster_core::storage::historical::manager::{
    finish_interrupted_clear, move_former_log, process_log_queues,
};
use smartcoaster_core::storage::historical::messaging::{
    HistoricalLogChannel, HistoricalLogMessage,
};
use smartcoaster_core::storage::historical::{LogEncodeDecode, RetrievedLogEntry, SimpleLogEntry};
use smartcoaster_core::storage::storage_manager::{LogRecord, StorageManager, StoredLogConfig};
use smartcoaster_test_macros::req;

static READ_CHANNEL: HistoricalLogChannel = PubSubChannel::new();

const SECTOR: u32 = SECTOR_SIZE as u32;
const LOG_SECTORS: u32 = 12;
const LOG: StoredLogConfig = config(0..LOG_SECTORS * SECTOR);
const FORMER: StoredLogConfig = config(LOG.storage_range.end..LOG.storage_range.end + 2 * SECTOR);
const SETTINGS: Range<u32> = FORMER.storage_range.end..FORMER.storage_range.end + 2 * SECTOR;
/// Coasters in use will have this in flash, so it must not change
const MARK_KEY: u16 = 12;
const CALIBRATION: (u16, StoredDataValue) = (1, StoredDataValue::Float(0.04));

const fn config(storage_range: Range<u32>) -> StoredLogConfig {
    StoredLogConfig {
        storage_range,
        allow_overwrite_old: true,
    }
}

/// The storage with only what is in flash. Requests from before are forgotten.
async fn restart(flash: &RamFlash) -> SharedStorage {
    let mut discarded = Storage::new();
    let unused = RamFlash::with_size(SETTINGS.end);
    discarded.initialise(unused, SETTINGS).await;
    process_log_queues(&SharedStorage::new(discarded)).await;
    let mut storage = Storage::new();
    storage.initialise(flash.clone(), SETTINGS).await;
    SharedStorage::new(storage)
}

fn time(n: u32) -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    date.and_hms_opt(0, 0, 0).unwrap() + TimeDelta::minutes(n.into())
}

/// Asks for a record to be written
async fn queue(log: &StoredLogConfig, n: u32) {
    let data = StoredDataValue::UInt(n);
    let mut log = HistoricalLogAccessor::new(log.clone());
    log.log_data(time(n), SimpleLogEntry { data }).await;
}

async fn write(storage: &SharedStorage, log: &StoredLogConfig, numbers: Range<u32>) {
    for n in numbers {
        queue(log, n).await;
        process_log_queues(storage).await;
    }
}

fn number(entry: &RetrievedLogEntry) -> u32 {
    match SimpleLogEntry::from_bytes(&entry.data).unwrap().data {
        StoredDataValue::UInt(n) => n,
        other => panic!("{other:?}"),
    }
}

async fn stored(storage: &SharedStorage) -> Vec<u32> {
    let mut numbers = Vec::new();
    let visit = async |record: &LogRecord| {
        numbers.push(number(
            &RetrievedLogEntry::from_buffer(record.buffer()).unwrap(),
        ));
        ControlFlow::Continue(())
    };
    let read = storage.lock().await.read_log(&LOG, visit).await;
    read.unwrap();
    numbers
}

/// Asks for all records, and gives the numbers of those that are sent
async fn receive() -> Vec<u32> {
    let log = HistoricalLogAccessor::new(LOG);
    log.get_log_data_after_timestamp(time(0), &READ_CHANNEL)
        .await;
    let mut subscriber = READ_CHANNEL.subscriber().unwrap();
    let mut numbers = Vec::new();
    while let HistoricalLogMessage::Record(entry) = subscriber.next_message_pure().await {
        numbers.push(number(&entry));
    }
    numbers
}

async fn mark(storage: &SharedStorage) -> Option<StoredDataValue> {
    let mut storage = storage.lock().await;
    storage.read_key_value_pair(MARK_KEY).await.unwrap()
}

/// What the storage task does before it handles requests
async fn start_up(storage: &SharedStorage) {
    let finished = finish_interrupted_clear(storage, &FORMER, &LOG).await;
    finished.unwrap();
    move_former_log(storage, &FORMER, &LOG).await.unwrap();
}

/// A coaster in use, with this many records
async fn coaster(records: u32) -> RamFlash {
    let flash = RamFlash::with_size(SETTINGS.end);
    let storage = restart(&flash).await;
    let (key, value) = CALIBRATION;
    let saved = storage.lock().await.save_key_value_pair(key, value).await;
    saved.unwrap();
    write(&storage, &LOG, 0..records).await;
    flash
}

/// As it is when the power was lost after this many sectors had been erased
async fn interrupted(records: u32, erased: usize) -> RamFlash {
    let flash = coaster(records).await;
    let storage = restart(&flash).await;
    let mut storage = storage.lock().await;
    let mark = StoredDataValue::SmallUInt(1);
    storage.save_key_value_pair(MARK_KEY, mark).await.unwrap();
    for sector in 0..erased {
        storage.clear_log_sector(&LOG, sector).await.unwrap();
    }
    flash
}

#[test]
#[req("SET-10", "NVM-02")]
fn a_clear_is_finished_after_the_power_was_lost_at_any_point() {
    run_slowly(async {
        const RECORDS: u32 = 400;
        let old = coaster(RECORDS).await;
        let before: Vec<_> = (0..RECORDS).collect();
        let (mut untouched, mut finished) = (0, 0);
        for steps in 0.. {
            let flash = old.copy();
            let storage = restart(&flash).await;
            HistoricalLogAccessor::new(LOG).clear_log().await;
            flash.lose_power_after(steps);
            process_log_queues(&storage).await;
            let lost = flash.restore_power();
            let erases = flash.erases();

            let storage = restart(&flash).await;
            start_up(&storage).await;
            let mut expected = stored(&storage).await;
            if expected.is_empty() {
                finished += 1;
            } else {
                assert!(expected == before, "a part is left after {steps} steps");
                assert_eq!(erases, 0, "it had begun after {steps} steps");
                untouched += 1;
            }

            // What is logged from now on is kept
            write(&storage, &LOG, 1000..1001).await;
            expected.push(1000);
            let storage = restart(&flash).await;
            start_up(&storage).await;
            assert!(stored(&storage).await == expected, "after {steps} steps");
            let calibration = storage
                .lock()
                .await
                .read_key_value_pair(CALIBRATION.0)
                .await;
            assert_eq!(calibration.unwrap(), Some(CALIBRATION.1));
            if !lost {
                break;
            }
        }
        assert!(untouched > 0 && finished > 10, "{untouched}, {finished}");
    });
}

#[test]
#[req("SET-10", "NVM-05")]
fn the_log_can_be_read_while_a_clear_is_finished() {
    run_slowly(async {
        let flash = interrupted(900, 2).await;
        let storage = restart(&flash).await;
        let before = flash.erases();
        queue(&LOG, 1000).await;
        let user = async {
            yield_now().await;
            let numbers = receive().await;
            (numbers, flash.erases() - before)
        };
        let start = async {
            start_up(&storage).await;
            process_log_queues(&storage).await;
        };
        let ((numbers, erases), ()) = join(user, start).await;
        assert_eq!(numbers, [1000]);
        assert!(erases < 5, "it waited for {erases} sectors");
        assert_eq!(stored(&storage).await, [1000]);
        assert_eq!(mark(&storage).await, Some(StoredDataValue::SmallUInt(0)));
    });
}

/// A coaster that went back to older firmware in the middle of a clear, and was then updated again.
#[test]
#[req("SET-10", "NVM-02")]
fn records_of_older_firmware_are_kept_when_a_clear_is_finished() {
    run_slowly(async {
        let flash = interrupted(900, 2).await;
        let storage = restart(&flash).await;
        write(&storage, &FORMER, 2000..2030).await;
        let expected: Vec<_> = (2000..2030).collect();

        let storage = restart(&flash).await;
        let start = async {
            start_up(&storage).await;
            process_log_queues(&storage).await;
        };
        let (numbers, ()) = join(receive(), start).await;
        assert_eq!(numbers, expected);
        assert_eq!(stored(&storage).await, expected);
    });
}

/// Otherwise the next start would erase what has been logged since.
#[test]
#[req("SET-10", "NVM-02")]
fn a_clear_that_fails_with_the_power_on_is_not_finished_later() {
    run_slowly(async {
        let flash = coaster(100).await;
        let storage = restart(&flash).await;
        flash.set_erases_fail(true);
        HistoricalLogAccessor::new(LOG).clear_log().await;
        process_log_queues(&storage).await;
        flash.set_erases_fail(false);
        assert_eq!(mark(&storage).await, Some(StoredDataValue::SmallUInt(0)));

        write(&storage, &LOG, 100..101).await;
        let storage = restart(&flash).await;
        start_up(&storage).await;
        assert_eq!(stored(&storage).await, (0..101).collect::<Vec<_>>());
    });
}
