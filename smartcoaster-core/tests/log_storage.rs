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

//! CT-STO, in part: the history log on a fake flash. NVM-02, SET-10.
//!
//! One test only, because the log is shared through a `static`.

mod common;

use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use common::{RamFlash, SETTINGS_RANGE, SharedStorage, Storage, run_slowly, storage_after_restart};
use embassy_futures::join::join;
use embassy_sync::pubsub::PubSubChannel;
use smartcoaster_core::rtc::signal::RTC_TIME_UPDATE;
use smartcoaster_core::storage::StoredDataValue;
use smartcoaster_core::storage::historical::accessor::HistoricalLogAccessor;
use smartcoaster_core::storage::historical::manager::process_log_queues;
use smartcoaster_core::storage::historical::messaging::{
    HistoricalLogChannel, HistoricalLogMessage,
};
use smartcoaster_core::storage::historical::{DATA_BUFFER_SIZE, LogEncodeDecode, SimpleLogEntry};
use smartcoaster_core::storage::storage_manager::{StorageManager, StoredLogConfig};
use smartcoaster_test_macros::req;

static STORAGE: SharedStorage = SharedStorage::new(Storage::new());
static READ_CHANNEL: HistoricalLogChannel = PubSubChannel::new();

/// Smaller than on the coaster, so that it fills up quickly
const SECTORS: u32 = 3;

fn log_config() -> StoredLogConfig {
    StoredLogConfig {
        storage_range: 0..SECTORS * 4096,
        allow_overwrite_old: true,
    }
}

fn start() -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
    date.and_hms_opt(9, 0, 0).unwrap()
}

/// Entry `n` is written `n` minutes after the start
fn time(n: u32) -> NaiveDateTime {
    start() + TimeDelta::minutes(n.into())
}

async fn write(log: &mut HistoricalLogAccessor, n: u32) {
    RTC_TIME_UPDATE.sender().send(time(n));
    log.log_simple_data(StoredDataValue::UInt(n)).await;
}

/// The numbers of the entries written at or after `from`
async fn read(log: &HistoricalLogAccessor, from: NaiveDateTime) -> Vec<u32> {
    log.get_log_data_after_timestamp(from, &READ_CHANNEL).await;
    let mut subscriber = READ_CHANNEL.subscriber().unwrap();
    let receive = async {
        let mut entries = Vec::new();
        loop {
            match subscriber.next_message_pure().await {
                HistoricalLogMessage::EndOfRead() => return entries,
                HistoricalLogMessage::Error() => panic!("read failed"),
                HistoricalLogMessage::Record(entry) => {
                    let data = SimpleLogEntry::from_bytes(&entry.data).unwrap().data;
                    let StoredDataValue::UInt(n) = data else {
                        panic!("{data:?}")
                    };
                    assert_eq!(entry.timestamp, time(n));
                    entries.push(n);
                }
            }
        }
    };
    join(receive, process_log_queues(&STORAGE)).await.0
}

#[test]
#[req("NVM-02", "SET-10")]
fn history_is_kept_read_back_and_cleared() {
    run_slowly(async {
        let flash = RamFlash::new();
        STORAGE
            .lock()
            .await
            .initialise(flash.clone(), SETTINGS_RANGE)
            .await;
        let mut log = HistoricalLogAccessor::new(log_config());
        assert_eq!(read(&log, start()).await, []);

        // Nothing is in flash until the storage task runs
        for n in 0..3 {
            write(&mut log, n).await;
        }
        let config = log_config();
        let mut stored = [[0; DATA_BUFFER_SIZE]; 5];
        let mut restarted = storage_after_restart(&flash).await;
        let count = restarted.get_log_items(&config, 0, 5, &mut stored);
        assert_eq!(count.await.unwrap(), 0);
        process_log_queues(&STORAGE).await;

        // The bytes in flash. Coasters in use hold history in this format, so it must not change
        let count = restarted.get_log_items(&config, 0, 5, &mut stored);
        assert_eq!(count.await.unwrap(), 3);
        let expected = [0xEA, 0x07, 12, 30, 9, 2, 0, 0, 0, 0, 3, 2, 0, 0, 0];
        assert_eq!(stored[2][..expected.len()], expected);

        // Reading starts at any point. Entries are read in groups of 5, so try each place in a group
        for n in 3..12 {
            write(&mut log, n).await;
            process_log_queues(&STORAGE).await;
        }
        for first in 0..=12 {
            let expected: Vec<u32> = (first..12).collect();
            assert_eq!(read(&log, time(first)).await, expected);
        }
        let between = time(4) + TimeDelta::seconds(1);
        assert_eq!(read(&log, between).await[0], 5);

        // When the log is full, the oldest entries make room
        let last = 1000;
        for n in 12..=last {
            write(&mut log, n).await;
            process_log_queues(&STORAGE).await;
        }
        let kept = read(&log, start()).await;
        let first = kept[0];
        assert!(first > 0, "the log did not fill up");
        assert_eq!(kept, (first..=last).collect::<Vec<u32>>());
        assert!(kept.len() > 200, "only {} entries kept", kept.len());

        // Reading from any entry, in every sector, also those that are before the newest one in flash
        for from in first..=last {
            let expected: Vec<u32> = (from..=last).collect();
            assert_eq!(read(&log, time(from)).await, expected);
        }
        assert_eq!(read(&log, time(last + 1)).await, []);

        log.clear_log().await;
        assert_eq!(read(&log, start()).await, []);
        write(&mut log, 1).await;
        assert_eq!(read(&log, start()).await, [1]);
    });
}
