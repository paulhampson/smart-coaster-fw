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

//! CT-STO, in part: a log of the size on the coaster, when it is full. MON-07, NVM-04, NVM-05, SET-10.
//!
//! Each test begins with `start`, because the requests for the log are shared through a `static`.

mod common;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use common::{FULL_LOG_RANGE, RamFlash, SECTOR_SIZE, SharedStorage, Storage, run_slowly};
use embassy_futures::join::join;
use embassy_futures::select::{Either, select};
use embassy_futures::yield_now;
use embassy_sync::pubsub::PubSubChannel;
use smartcoaster_core::storage::StoredDataValue;
use smartcoaster_core::storage::historical::accessor::HistoricalLogAccessor;
use smartcoaster_core::storage::historical::manager::process_log_queues;
use smartcoaster_core::storage::historical::messaging::{
    HistoricalLogChannel, HistoricalLogMessage,
};
use smartcoaster_core::storage::historical::{LogEncodeDecode, SimpleLogEntry};
use smartcoaster_core::storage::storage_manager::StoredLogConfig;
use smartcoaster_test_macros::req;
use std::sync::OnceLock;

static STORAGE: SharedStorage = SharedStorage::new(Storage::new());
static READ_CHANNEL: HistoricalLogChannel = PubSubChannel::new();

const SECTORS: u32 = FULL_LOG_RANGE.end / SECTOR_SIZE as u32;
/// Of the size of the records on the coaster
const SECTOR_RECORDS: u32 = 85;
const MINUTES_A_DAY: u32 = 24 * 60;
/// Records for drinks and changes, besides the one each minute
const MORE_A_DAY: u32 = 100;

/// Clearing the log leaves a mark there
const SETTINGS: core::ops::Range<u32> =
    FULL_LOG_RANGE.end..FULL_LOG_RANGE.end + 2 * SECTOR_SIZE as u32;

const LOG: StoredLogConfig = StoredLogConfig {
    storage_range: FULL_LOG_RANGE,
    allow_overwrite_old: true,
};

/// Record `n` is written `n` minutes after this
fn time(n: u32) -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    date.and_time(NaiveTime::MIN) + TimeDelta::minutes(n.into())
}

/// As long as the drink monitor's data. The first part is a number, and the rest is not used
struct Record(u32);

impl LogEncodeDecode for Record {
    fn encode(
        &self,
        buffer: &mut [u8],
    ) -> Result<usize, smartcoaster_core::storage::historical::LogEncodeDecodeError> {
        let data = StoredDataValue::UInt(self.0);
        SimpleLogEntry { data }.encode(buffer)?;
        Ok(30)
    }

    fn from_bytes(
        _: &[u8],
    ) -> Result<Self, smartcoaster_core::storage::historical::LogEncodeDecodeError> {
        unimplemented!("read as a SimpleLogEntry")
    }
}

async fn write(numbers: core::ops::Range<u32>) {
    let mut log = HistoricalLogAccessor::new(LOG);
    for n in numbers {
        log.log_data(time(n), Record(n)).await;
        process_log_queues(&STORAGE).await;
    }
}

/// Starts with a new log, and writes this many records.
async fn start(records: u32) -> RamFlash {
    let flash = RamFlash::with_size(SETTINGS.end);
    STORAGE
        .lock()
        .await
        .initialise(flash.clone(), SETTINGS)
        .await;
    process_log_queues(&STORAGE).await;
    write(0..records).await;
    flash
}

const FULL: u32 = SECTORS * SECTOR_RECORDS;

/// Starts with a log that has just become full. It is written only once, because that takes a while.
async fn start_full() -> RamFlash {
    static WRITTEN: OnceLock<RamFlash> = OnceLock::new();
    if WRITTEN.get().is_none() {
        let _ = WRITTEN.set(start(FULL).await);
    }
    let flash = WRITTEN.get().unwrap().copy();
    STORAGE
        .lock()
        .await
        .initialise(flash.clone(), SETTINGS)
        .await;
    flash
}

/// The numbers of the records that are sent for this request
async fn receive(from: NaiveDateTime) -> Vec<u32> {
    let log = HistoricalLogAccessor::new(LOG);
    log.get_log_data_after_timestamp(from, &READ_CHANNEL).await;
    let mut subscriber = READ_CHANNEL.subscriber().unwrap();
    let mut numbers = Vec::new();
    while let HistoricalLogMessage::Record(entry) = subscriber.next_message_pure().await {
        match SimpleLogEntry::from_bytes(&entry.data).unwrap().data {
            StoredDataValue::UInt(n) => numbers.push(n),
            other => panic!("{other:?}"),
        }
    }
    numbers
}

async fn read(from: NaiveDateTime) -> Vec<u32> {
    join(receive(from), process_log_queues(&STORAGE)).await.0
}

/// Runs the storage task's work on the log, and gives the most that `flash_use` went up without another task running.
async fn most_in_one_go(flash_use: impl Fn() -> usize) -> usize {
    let mut most = 0;
    let other_task = async {
        let mut before = flash_use();
        loop {
            yield_now().await;
            let now = flash_use();
            most = most.max(now - before);
            before = now;
        }
    };
    let ended = select(process_log_queues(&STORAGE), other_task).await;
    assert!(matches!(ended, Either::First(())));
    most
}

#[test]
#[req("NVM-04")]
fn a_full_log_keeps_the_newest_28_days() {
    const FEWEST: u32 = (SECTORS - 1) * SECTOR_RECORDS + 1;
    const { assert!(FEWEST >= 28 * (MINUTES_A_DAY + MORE_A_DAY)) };
    run_slowly(async {
        start_full().await;
        assert_eq!(read(time(0)).await, (0..FULL).collect::<Vec<_>>());
        // The next one needs the oldest sector
        write(FULL..FULL + 1).await;
        let expected: Vec<_> = (FULL + 1 - FEWEST..FULL + 1).collect();
        assert_eq!(read(time(0)).await, expected);
    });
}

/// Each read takes about 70 µs on a coaster, so this is well under half a second.
#[test]
#[req("MON-07", "NVM-05")]
fn the_last_hour_of_a_full_log_is_found_quickly() {
    run_slowly(async {
        let flash = start_full().await;
        // The hour ends in the first sector, and begins in the last
        write(FULL..FULL + 30).await;
        for minutes in [60, 1440] {
            flash.take_reads();
            let first = FULL + 30 - minutes;
            let expected: Vec<_> = (first..FULL + 30).collect();
            assert_eq!(read(time(first)).await, expected);
            let reads = flash.take_reads() as u32;
            // Two for each record, with those of the sector that it starts in, and some for each sector
            let limit = 5 * SECTORS + 2 * (minutes + 2 * SECTOR_RECORDS) + 200;
            assert!(reads <= limit, "{reads} reads, limit {limit}");
        }
    });
}

/// These would otherwise count for as long as the log keeps them, which is a month.
#[test]
#[req("MON-07", "MON-08")]
fn records_from_a_wrong_date_are_not_found_later() {
    run_slowly(async {
        start(100).await;
        write(50_000..50_010).await;
        write(100..500).await;
        assert_eq!(read(time(440)).await, (440..500).collect::<Vec<_>>());
    });
}

#[test]
#[req("NVM-05")]
fn other_tasks_run_while_a_full_log_is_read() {
    run_slowly(async {
        let flash = start_full().await;
        let total = std::cell::Cell::new(0);
        let reads = || {
            total.set(total.get() + flash.take_reads());
            total.get()
        };
        let log = async {
            let (_, most) = join(receive(time(FULL - 60)), most_in_one_go(reads)).await;
            most
        };
        // Finding the oldest sector looks at all of them, and then there are two reads for each record
        let limit = 8 * SECTORS + 2 * SECTOR_RECORDS;
        let most = log.await;
        assert!(most <= limit as usize, "{most} reads, limit {limit}");
    });
}

#[test]
#[req("NVM-05", "SET-10")]
fn a_full_log_is_cleared_one_sector_at_a_time() {
    run_slowly(async {
        let records = 20 * SECTOR_RECORDS + 1;
        let flash = start(records).await;
        HistoricalLogAccessor::new(LOG).clear_log().await;
        assert_eq!(most_in_one_go(|| flash.erases()).await, 1);
        assert_eq!(flash.erases(), 21, "empty sectors do not need it");
        assert_eq!(read(time(0)).await, []);
    });
}

/// The drink monitor logs and reads while the log is being cleared. It must not wait, because it watches the scale too.
#[test]
#[req("NVM-05", "SET-10")]
fn the_log_can_be_used_while_it_is_being_cleared() {
    run_slowly(async {
        let records = 20 * SECTOR_RECORDS;
        let flash = start(records).await;
        let mut log = HistoricalLogAccessor::new(LOG);
        log.clear_log().await;
        let user = async {
            while flash.erases() < 5 {
                yield_now().await;
            }
            assert_eq!(receive(time(0)).await, [], "it counts as empty");
            log.log_data(time(records), Record(records)).await;
            flash.erases()
        };
        let (erased, ()) = join(user, process_log_queues(&STORAGE)).await;
        assert!(erased < 20, "it waited until the end");
        assert_eq!(read(time(0)).await, [records]);
    });
}

/// A drink during a clear would otherwise be missing from the last hour until the next minute.
#[test]
#[req("MON-07", "SET-10")]
fn new_records_are_read_while_the_log_is_being_cleared() {
    run_slowly(async {
        for is_cleared_again in [false, true] {
            let records = 20 * SECTOR_RECORDS;
            let flash = start(records).await;
            let mut log = HistoricalLogAccessor::new(LOG);
            log.clear_log().await;
            let user = async {
                while flash.erases() < 5 {
                    yield_now().await;
                }
                for n in records..records + 3 {
                    log.log_data(time(n), Record(n)).await;
                }
                let mut expected = vec![records + 1, records + 2];
                if is_cleared_again {
                    log.clear_log().await;
                    log.log_data(time(records + 3), Record(records + 3)).await;
                    expected = vec![records + 3];
                }
                assert_eq!(receive(time(records + 1)).await, expected);
                assert!(flash.erases() < 20, "it waited until the end");
            };
            join(user, process_log_queues(&STORAGE)).await;
            let first = if is_cleared_again {
                records + 3
            } else {
                records
            };
            let expected: Vec<_> = (first..records + 3 + u32::from(is_cleared_again)).collect();
            assert_eq!(read(time(0)).await, expected, "after the clear");
        }
    });
}

/// After the clock has been set back, there are records from before with a later time, for as long as the log keeps them.
#[test]
#[req("MON-07", "MON-08")]
fn only_records_from_the_time_asked_for_are_read() {
    run_slowly(async {
        start(0).await;
        for n in [100, 5000, 5001, 200, 201, 300] {
            write(n..n + 1).await;
        }
        assert_eq!(read(time(201)).await, [5000, 5001, 201, 300]);
    });
}
