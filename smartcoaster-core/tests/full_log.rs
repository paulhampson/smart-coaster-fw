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

//! CT-STO, in part: a log of the size on the coaster, when it is full. MON-08, NVM-04.
//!
//! Each test begins with `clean_start`, because the log and the time are shared through `static`s.

mod common;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use common::drink_monitor::{
    STORAGE, Scale, Sent, assert_last, clean_start, log_config, run_monitor,
};
use common::{MemorySettings, RamFlash, run_slowly, storage_after_restart, wait_ms};
use smartcoaster_core::drink_monitor::log_data::DrinkMonitorLogData;
use smartcoaster_core::drink_monitor::messaging::DrinkMonitoringUpdate as Update;
use smartcoaster_core::hmi::screens::settings_menu::monitoring_options::MonitoringTargetPeriodOptions;
use smartcoaster_core::rtc::signal::RTC_TIME_UPDATE;
use smartcoaster_core::storage::historical::accessor::HistoricalLogAccessor;
use smartcoaster_core::storage::historical::manager::process_log_queues;
use smartcoaster_core::storage::historical::{
    DATA_BUFFER_SIZE, LogEncodeDecode, RetrievedLogEntry,
};
use smartcoaster_core::storage::storage_manager::StorageManager;
use smartcoaster_test_macros::req;
use std::cell::Cell;

/// Entry `n` is written `n` minutes after midnight
fn time(n: u32) -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
    date.and_time(NaiveTime::MIN) + TimeDelta::minutes(n.into())
}

/// Writes one entry a minute, each for a drink of 1 ml
async fn write(log: &mut HistoricalLogAccessor, minutes: core::ops::Range<u32>) {
    for n in minutes {
        RTC_TIME_UPDATE.sender().send(time(n));
        let entry = DrinkMonitorLogData::new(
            125.0,
            2000,
            MonitoringTargetPeriodOptions::Daily,
            n as f32,
            NaiveTime::MIN,
            1.0,
        );
        log.log_data(entry).await;
        process_log_queues(&STORAGE).await;
    }
}

/// The minutes of the entries in flash
async fn kept(flash: &RamFlash) -> Vec<u32> {
    let mut buffer = vec![[0; DATA_BUFFER_SIZE]; 1000];
    let mut storage = storage_after_restart(flash).await;
    let log = log_config();
    let count = storage.get_log_items(&log, 0, buffer.len(), &mut buffer);
    let count = count.await.unwrap();
    let minutes = buffer[..count].iter().map(|bytes| {
        let entry = RetrievedLogEntry::from_buffer(bytes).unwrap();
        let data = DrinkMonitorLogData::from_bytes(&entry.data).unwrap();
        assert_eq!(data.get_last_consumption(), 1.0);
        (entry.timestamp - time(0)).num_minutes() as u32
    });
    minutes.collect()
}

#[test]
#[req("NVM-04")]
fn full_log_keeps_the_newest_10_hours() {
    // Figures from section 6.3 of the architecture document
    const MOST: u32 = 680;
    const FEWEST: u32 = 596;
    run_slowly(async {
        let flash = RamFlash::new();
        clean_start(&flash, time(0)).await;
        let mut log = HistoricalLogAccessor::new(log_config());

        write(&mut log, 0..MOST).await;
        assert_eq!(kept(&flash).await, (0..MOST).collect::<Vec<_>>());
        for end in [MOST + 1, MOST + 2, 1400] {
            let written = kept(&flash).await.last().unwrap() + 1;
            write(&mut log, written..end).await;
            let kept = kept(&flash).await;
            let count = kept.len() as u32;
            assert!((FEWEST..=MOST).contains(&count), "{count} kept");
            assert_eq!(kept, (end - count..end).collect::<Vec<_>>());
            if end == MOST + 1 {
                assert_eq!(count, FEWEST);
            }
        }
    });
}

#[test]
#[req("MON-08", "NVM-04")]
fn last_hour_is_read_from_a_full_log() {
    run_slowly(async {
        let flash = RamFlash::new();
        clean_start(&flash, time(0)).await;
        let mut log = HistoricalLogAccessor::new(log_config());
        write(&mut log, 0..1000).await;

        // The monitor starts half a minute after the last entry, so 60 are less than an hour old
        let now = time(999) + TimeDelta::seconds(30);
        clean_start(&flash, now).await;
        let scale = Scale(Cell::new(Ok(0.0)));
        let sent = Sent::default();
        let script = async {
            wait_ms(5000).await;
            assert_last(&sent.take(), Update::LastHourConsumptionRate(60.0));

            // After 10 minutes, the regular update finds 50
            RTC_TIME_UPDATE.sender().send(now + TimeDelta::minutes(10));
            wait_ms(61_000).await;
            assert_last(&sent.take(), Update::LastHourConsumptionRate(50.0));
        };
        run_monitor(&scale, &MemorySettings::default(), &sent, script).await;
    });
}
