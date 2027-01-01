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

//! CT-STO, in part: the error log in flash. NVM-02, NVM-08.

mod common;

use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use common::{RamFlash, SECTOR_SIZE, SharedStorage, Storage, run, run_slowly};
use core::pin::pin;
use embassy_futures::poll_once;
use embassy_time::{Duration, Instant, MockDriver};
use smartcoaster_core::storage::StoredDataValue;
use smartcoaster_core::storage::error_log::store::{load_error_log, store_errors};
use smartcoaster_core::storage::error_log::{
    CAPACITY, ErrorEnd, ErrorKind, LoggedError, SharedErrorLog,
};
use smartcoaster_core::storage::layout;
use smartcoaster_core::storage::storage_manager::{LogRecord, StorageManager, StoredLogConfig};
use smartcoaster_test_macros::req;
use std::ops::{ControlFlow, Range};

const SCALE: ErrorKind = ErrorKind::ScaleNotAnswering;
const SETTING: ErrorKind = ErrorKind::SettingNotSaved;

/// As on the coaster, with the settings directly after it. A write outside the area would damage them.
const AREA: Range<u32> = 0..0x4000;
const SETTINGS: Range<u32> = AREA.end..AREA.end + 0x2000;

fn noon() -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    date.and_hms_opt(12, 0, 0).unwrap()
}

/// The tests in a program share the processor's timer, so the clock is worked out from it.
fn clock() -> NaiveDateTime {
    noon() + TimeDelta::seconds(Instant::now().as_secs() as i64)
}

fn pass(seconds: u64) {
    MockDriver::get().advance(Duration::from_secs(seconds));
}

/// A coaster that has started with this flash.
struct Coaster {
    storage: SharedStorage,
    log: SharedErrorLog,
}

impl Coaster {
    async fn start(flash: &RamFlash) -> Self {
        let mut storage = Storage::new();
        storage.initialise(flash.clone(), SETTINGS).await;
        let coaster = Self {
            storage: SharedStorage::new(storage),
            log: SharedErrorLog::new(),
        };
        load_error_log(&coaster.storage, &AREA, &coaster.log).await;
        coaster.log.read_clock(clock());
        coaster
    }

    async fn store(&self) {
        store_errors(&self.storage, &AREA, &self.log).await;
    }

    fn errors(&self) -> Vec<LoggedError> {
        self.log.with(|log| log.newest_first().collect())
    }

    fn numbers(&self) -> Vec<u32> {
        self.errors().iter().map(|error| error.number).collect()
    }

    /// Logs this many errors, each in an entry of its own.
    async fn add(&self, count: usize) {
        for _ in 0..count {
            pass(3601);
            self.log.happen(SETTING);
            self.store().await;
        }
    }
}

fn new_flash() -> RamFlash {
    RamFlash::with_size(SETTINGS.end)
}

#[test]
#[req("NVM-08")]
fn errors_survive_a_restart() {
    run_slowly(async {
        let flash = new_flash();
        let coaster = Coaster::start(&flash).await;
        assert_eq!(coaster.errors(), []);
        coaster.log.start(SCALE);
        pass(20);
        coaster.log.end(SCALE);
        coaster.log.happen(SETTING);
        coaster.store().await;
        let logged = coaster.errors();
        assert_eq!(logged.len(), 2);

        let coaster = Coaster::start(&flash).await;
        assert_eq!(coaster.errors(), logged);

        // A new entry after a restart, also within the hour
        coaster.log.happen(SETTING);
        coaster.store().await;
        let after = Coaster::start(&flash).await.errors();
        assert_eq!(after[1..], logged);
        assert_eq!((after[0].number, after[0].count), (3, 1));
    });
}

#[test]
#[req("NVM-08")]
fn the_end_is_not_known_if_the_power_is_lost_during_an_error() {
    run_slowly(async {
        let flash = new_flash();
        let coaster = Coaster::start(&flash).await;
        let start = clock();
        coaster.log.start(SCALE);
        coaster.store().await;
        assert_eq!(coaster.errors()[0].end, ErrorEnd::Now);

        let coaster = Coaster::start(&flash).await;
        let expected = LoggedError {
            number: 1,
            kind: Some(SCALE),
            first: Some(start),
            end: ErrorEnd::NotKnown,
            count: 1,
        };
        assert_eq!(coaster.errors(), [expected]);
        // The scale works now. That says nothing about when the error ended
        coaster.log.end(SCALE);
        assert_eq!(coaster.errors(), [expected]);
    });
}

#[test]
#[req("NVM-08")]
fn errors_from_before_the_log_is_read_are_added_to_it() {
    run_slowly(async {
        let flash = new_flash();
        let coaster = Coaster::start(&flash).await;
        coaster.add(150).await;
        let before = coaster.errors();

        let mut storage = Storage::new();
        storage.initialise(flash.clone(), SETTINGS).await;
        let coaster = Coaster {
            storage: SharedStorage::new(storage),
            log: SharedErrorLog::new(),
        };
        coaster.log.read_clock(clock());
        coaster.log.start(SCALE);
        coaster.log.happen(SETTING);
        load_error_log(&coaster.storage, &AREA, &coaster.log).await;
        coaster.log.end(SCALE);
        assert_eq!(
            coaster.numbers(),
            (53..=152).rev().collect::<Vec<_>>(),
            "the numbers go on"
        );
        let errors = coaster.errors();
        assert_eq!(errors[2..], before[..CAPACITY - 2]);
        assert_eq!(errors[0].kind, Some(SETTING));
        assert_eq!(errors[1].kind, Some(SCALE));
        assert_eq!(errors[1].end, ErrorEnd::At(clock()));
        coaster.store().await;
        assert_eq!(Coaster::start(&flash).await.errors(), errors);
    });
}

#[test]
#[req("NVM-08")]
fn the_newest_hundred_survive() {
    run_slowly(async {
        let flash = new_flash();
        for _ in 0..30 {
            // More than one round of the area, with restarts in between
            let coaster = Coaster::start(&flash).await;
            coaster.add(37).await;
            let errors = coaster.errors();
            assert_eq!(Coaster::start(&flash).await.errors(), errors);
        }
        let numbers = Coaster::start(&flash).await.numbers();
        assert_eq!(numbers, (1011..=1110).rev().collect::<Vec<_>>());
        assert!(flash.erases() > 4, "the area did not fill up");
    });
}

#[test]
#[req("NVM-08")]
fn an_error_that_repeats_for_days_does_not_push_out_others() {
    run_slowly(async {
        let flash = new_flash();
        let coaster = Coaster::start(&flash).await;
        coaster.add(99).await;
        let others = coaster.errors();
        let erases = flash.erases();

        const DAYS: u64 = 3;
        for _ in 0..DAYS * 24 * 60 {
            coaster.log.start(SCALE);
            pass(20);
            coaster.store().await;
            coaster.log.end(SCALE);
            pass(40);
            coaster.store().await;
        }
        pass(600);
        coaster.store().await;
        let errors = Coaster::start(&flash).await.errors();
        assert_eq!(errors[1..], others);
        assert_eq!(errors[0].count, (DAYS * 24 * 60) as u16);
        let erases = flash.erases() - erases;
        assert!(erases <= 2 * DAYS as usize, "{erases} sectors were erased");
    });
}

/// How many entries are written
async fn writes(coaster: &Coaster, flash: &RamFlash) -> usize {
    let before = programmed(flash);
    coaster.store().await;
    let changed = programmed(flash) - before;
    // An entry has 16 bytes, a key of 2 and a header of 8. Some of the bytes can be 0xFF
    changed.div_ceil(26)
}

fn programmed(flash: &RamFlash) -> usize {
    flash
        .contents()
        .iter()
        .filter(|byte| **byte != 0xFF)
        .count()
}

#[test]
#[req("NVM-08")]
fn an_error_that_repeats_is_stored_at_once_and_then_every_10_minutes() {
    run_slowly(async {
        let flash = new_flash();
        let coaster = Coaster::start(&flash).await;
        assert_eq!(writes(&coaster, &flash).await, 0);
        coaster.log.start(SCALE);
        assert!(writes(&coaster, &flash).await > 0, "the start");
        assert_eq!(writes(&coaster, &flash).await, 0);
        pass(2);
        coaster.log.end(SCALE);
        assert!(writes(&coaster, &flash).await > 0, "the first end");

        for repeat in 0..59 {
            pass(5);
            coaster.log.start(SCALE);
            // From the first repeat on, the flash says that it still lasts
            assert_eq!(writes(&coaster, &flash).await > 0, repeat == 0);
            pass(5);
            coaster.log.end(SCALE);
            assert_eq!(writes(&coaster, &flash).await, 0);
        }
        pass(15);
        assert!(writes(&coaster, &flash).await > 0, "after 10 minutes");
        let stored = Coaster::start(&flash).await.errors();
        assert_eq!(stored, coaster.errors());
        assert_eq!(stored[0].count, 60);
    });
}

#[test]
#[req("NVM-08")]
fn no_old_end_is_shown_if_the_power_is_lost_during_a_repeat() {
    run_slowly(async {
        let flash = new_flash();
        let coaster = Coaster::start(&flash).await;
        let stored = async || Coaster::start(&flash).await.errors();
        coaster.log.start(SCALE);
        coaster.store().await;
        pass(2);
        coaster.log.end(SCALE);
        coaster.store().await;

        pass(60);
        coaster.log.start(SCALE);
        coaster.store().await;
        let [error] = stored().await[..] else {
            panic!("{:?}", stored().await)
        };
        assert_eq!((error.count, error.end), (2, ErrorEnd::NotKnown));

        // Also at a later repeat, after the end has been stored
        pass(1);
        coaster.log.end(SCALE);
        pass(600);
        coaster.store().await;
        assert_eq!(stored().await, coaster.errors());
        coaster.log.start(SCALE);
        coaster.store().await;
        let error = stored().await[0];
        assert_eq!((error.count, error.end), (3, ErrorEnd::NotKnown));
    });
}

/// The end is stored at the same time as the error comes back, so the new start is not in it.
#[test]
#[req("NVM-08")]
fn a_repeat_that_begins_while_the_end_is_stored_is_stored_too() {
    run_slowly(async {
        let flash = new_flash();
        let coaster = Coaster::start(&flash).await;
        coaster.log.start(SCALE);
        coaster.store().await;
        coaster.log.end(SCALE);
        {
            let storage = coaster.storage.lock().await;
            let mut store = pin!(coaster.store());
            assert!(poll_once(store.as_mut()).is_pending());
            coaster.log.start(SCALE);
            drop(storage);
            store.await;
        }
        let error = Coaster::start(&flash).await.errors()[0];
        assert_eq!((error.count, error.end), (2, ErrorEnd::NotKnown));
    });
}

#[test]
#[req("NVM-08")]
fn an_error_that_repeats_twice_a_second_does_not_wear_out_the_flash() {
    run_slowly(async {
        let flash = new_flash();
        let coaster = Coaster::start(&flash).await;
        let before = programmed(&flash);
        for _ in 0..2 * 3600 {
            coaster.log.start(SCALE);
            MockDriver::get().advance(Duration::from_millis(250));
            coaster.store().await;
            coaster.log.end(SCALE);
            MockDriver::get().advance(Duration::from_millis(250));
            coaster.store().await;
        }
        // At most 2 entries every 10 minutes, and the first two
        assert_eq!(flash.erases(), 0);
        let written = programmed(&flash) - before;
        assert!(written <= (2 * 6 + 2) * 26, "{written} bytes were written");
        assert_eq!(coaster.errors()[0].count, 2 * 3600);
    });
}

#[test]
#[req("NVM-08")]
fn a_cleared_log_stays_empty() {
    run_slowly(async {
        let flash = new_flash();
        let coaster = Coaster::start(&flash).await;
        coaster.add(120).await;
        coaster.log.clear();
        coaster.store().await;
        assert_eq!(Coaster::start(&flash).await.errors(), []);

        // And what comes after is kept, for more than one round
        let coaster = Coaster::start(&flash).await;
        coaster.add(3).await;
        assert_eq!(Coaster::start(&flash).await.numbers(), [123, 122, 121]);
        coaster.add(200).await;
        assert_eq!(Coaster::start(&flash).await.numbers().len(), CAPACITY);
    });
}

/// Does `operation` with the power lost after each step of it. The log must be as it was before or after.
async fn check_power_loss(flash: &RamFlash, operation: impl AsyncFn(&Coaster)) {
    let before = Coaster::start(flash).await.errors();
    let done = flash.copy();
    let coaster = Coaster::start(&done).await;
    operation(&coaster).await;
    coaster.store().await;
    let after = Coaster::start(&done).await.numbers();

    for steps in 0.. {
        let flash = flash.copy();
        let coaster = Coaster::start(&flash).await;
        flash.lose_power_after(steps);
        operation(&coaster).await;
        coaster.store().await;
        let lost = flash.restore_power();

        let coaster = Coaster::start(&flash).await;
        let errors = coaster.errors();
        assert!(
            errors == before || coaster.numbers() == after,
            "{steps}: {:?}",
            coaster.numbers()
        );
        // It can still be used
        coaster.add(2).await;
        assert_eq!(
            Coaster::start(&flash).await.errors(),
            coaster.errors(),
            "{steps}"
        );
        if !lost {
            assert!(steps > 0, "nothing was written");
            return;
        }
    }
}

#[test]
#[req("NVM-08")]
fn the_log_survives_power_loss_at_every_step() {
    run_slowly(async {
        let add = async |coaster: &Coaster| {
            pass(3601);
            coaster.log.happen(SETTING);
        };
        let clear = async |coaster: &Coaster| coaster.log.clear();
        let flash = new_flash();
        check_power_loss(&flash, add).await;
        let coaster = Coaster::start(&flash).await;
        coaster.add(5).await;
        check_power_loss(&flash, clear).await;

        // Each time that a sector has to be erased to make room
        let mut checked = 0;
        for _ in 0..1200 {
            let (before, erases) = (flash.copy(), flash.erases());
            coaster.add(1).await;
            if flash.erases() != erases && checked < 5 {
                check_power_loss(&before, add).await;
                checked += 1;
            }
        }
        assert_eq!(checked, 5);
        check_power_loss(&flash, clear).await;
    });
}

#[test]
#[req("NVM-08")]
fn an_area_that_is_not_empty_or_not_readable_is_started_again() {
    run_slowly(async {
        let size = AREA.end as usize;
        let mut random = 12345_u32;
        let mut noise = || {
            random = random.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (random >> 16) as u8
        };
        let mut cases = vec![vec![0; size], vec![0x55; size]];
        for _ in 0..50 {
            cases.push((0..size).map(|_| noise()).collect());
        }
        // Only a part of it
        let mut part = vec![0xFF; size];
        part[SECTOR_SIZE..2 * SECTOR_SIZE].fill_with(&mut noise);
        cases.push(part);
        // Sectors that look as if they are full
        let mut full = vec![0xFF; size];
        for sector in full.chunks_mut(SECTOR_SIZE) {
            sector[0] = 0;
            sector[SECTOR_SIZE - 1] = 0;
        }
        cases.push(full);

        for (case, mut contents) in cases.into_iter().enumerate() {
            contents.resize(SETTINGS.end as usize, 0xFF);
            let flash = RamFlash::with_contents(contents);
            let coaster = Coaster::start(&flash).await;
            assert_eq!(coaster.errors(), [], "case {case}");
            coaster.add(120).await;
            let errors = coaster.errors();
            assert_eq!(errors.len(), CAPACITY);
            assert_eq!(Coaster::start(&flash).await.errors(), errors, "{case}");
        }
    });
}

#[test]
#[req("NVM-08")]
fn errors_are_stored_later_if_the_flash_fails() {
    run_slowly(async {
        let flash = new_flash();
        let coaster = Coaster::start(&flash).await;
        flash.set_writes_fail(true);
        coaster.log.happen(SCALE);
        coaster.store().await;
        // It can be read meanwhile, and the failure is not an error of its own
        let errors = coaster.errors();
        assert_eq!(errors.len(), 1);
        assert_eq!(Coaster::start(&flash).await.errors(), []);

        flash.set_writes_fail(false);
        pass(600);
        coaster.store().await;
        assert_eq!(Coaster::start(&flash).await.errors(), errors);
    });
}

#[test]
#[req("NVM-08")]
fn a_clear_does_not_wait_after_the_flash_has_failed() {
    run_slowly(async {
        let flash = new_flash();
        let coaster = Coaster::start(&flash).await;
        coaster.add(3).await;
        flash.set_writes_fail(true);
        coaster.log.happen(SCALE);
        coaster.store().await;
        flash.set_writes_fail(false);
        pass(60);
        coaster.log.clear();
        coaster.store().await;
        assert_eq!(Coaster::start(&flash).await.errors(), []);
    });
}

#[test]
#[req("NVM-08")]
fn a_clear_does_not_wait_if_it_comes_while_a_store_fails() {
    run_slowly(async {
        let flash = new_flash();
        let coaster = Coaster::start(&flash).await;
        coaster.add(3).await;
        flash.set_writes_fail(true);
        coaster.log.happen(SCALE);
        {
            let storage = coaster.storage.lock().await;
            let mut store = pin!(coaster.store());
            assert!(poll_once(store.as_mut()).is_pending());
            coaster.log.clear();
            drop(storage);
            store.await;
        }
        flash.set_writes_fail(false);
        coaster.store().await;
        assert_eq!(Coaster::start(&flash).await.errors(), []);
    });
}

#[test]
#[req("NVM-08")]
fn a_clear_that_fails_is_tried_again_later() {
    run_slowly(async {
        let flash = new_flash();
        let coaster = Coaster::start(&flash).await;
        coaster.add(3).await;
        let errors = coaster.errors();
        flash.set_writes_fail(true);
        coaster.log.clear();
        coaster.store().await;
        flash.set_writes_fail(false);
        pass(590);
        coaster.store().await;
        assert_eq!(Coaster::start(&flash).await.errors(), errors);
        pass(10);
        coaster.store().await;
        assert_eq!(Coaster::start(&flash).await.errors(), []);
    });
}

#[test]
#[req("NVM-08")]
fn a_time_is_stored_once_it_is_known() {
    // The first 5 seconds after the start, so this needs a timer of its own
    let log = SharedErrorLog::new();
    let at = |seconds| Instant::MIN + Duration::from_secs(seconds);
    log.with(|log| log.start(SCALE, at(1)));
    assert!(log.with(|log| log.next_to_store(at(4))).is_none());
    log.with(|log| log.read_clock(noon(), at(4)));
    assert!(log.with(|log| log.next_to_store(at(4))).is_some());

    let log = SharedErrorLog::new();
    log.with(|log| log.start(SCALE, at(1)));
    assert!(log.with(|log| log.next_to_store(at(4))).is_none());
    assert!(log.with(|log| log.next_to_store(at(5))).is_some());
    log.with(|log| log.read_clock(noon(), at(6)));
    let first = log.with(|log| log.newest_first().next().unwrap().first);
    assert_eq!(first, None, "what is stored and what is shown differ");
}

#[test]
#[req("NVM-08")]
fn a_kind_of_error_from_newer_firmware_is_kept() {
    run_slowly(async {
        let flash = new_flash();
        let coaster = Coaster::start(&flash).await;
        coaster.add(1).await;
        // The stored format: kind, whether it has ended, count, number, first and last time in seconds since 2000
        let year_2000 = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap();
        let time = (noon() - year_2000.and_hms_opt(0, 0, 0).unwrap()).num_seconds();
        let time = (time as u32).to_le_bytes();
        let mut entry = vec![200, 1, 7, 0, 2, 0, 0, 0];
        entry.extend(time);
        entry.extend(time);
        let mut storage = coaster.storage.lock().await;
        storage.store_in_map(&AREA, 2, &entry).await.unwrap();
        drop(storage);

        let coaster = Coaster::start(&flash).await;
        let expected = LoggedError {
            number: 2,
            kind: None,
            first: Some(noon()),
            end: ErrorEnd::At(noon()),
            count: 7,
        };
        assert_eq!(coaster.errors()[0], expected);
        assert_eq!(expected.name(), "Unknown error");
        coaster.add(98).await;
        assert_eq!(Coaster::start(&flash).await.errors()[98], expected);
    });
}

const FLASH_START: u32 = 0x1000_0000;
/// Where firmware without an error log keeps its data
const OLD_PARTITION: u32 = 0x10DF_6000;
const OLD_LOG: Range<u32> = 0..0x20_0000;
const OLD_FORMER_LOG: Range<u32> = 0x20_0000..0x20_8000;
const OLD_SETTINGS: Range<u32> = 0x20_8000..0x20_A000;

const fn log_config(storage_range: Range<u32>) -> StoredLogConfig {
    StoredLogConfig {
        storage_range,
        allow_overwrite_old: true,
    }
}

#[test]
#[req("NVM-02", "NVM-08")]
fn stored_data_keeps_its_address_in_flash() {
    let address = |area: &Range<u32>| {
        let start = FLASH_START + layout::PARTITION.start;
        start + area.start..start + area.end
    };
    let old = |area: &Range<u32>| OLD_PARTITION + area.start..OLD_PARTITION + area.end;
    assert_eq!(address(&layout::CONSUMPTION_LOG), old(&OLD_LOG));
    assert_eq!(
        address(&layout::FORMER_CONSUMPTION_LOG),
        old(&OLD_FORMER_LOG)
    );
    assert_eq!(address(&layout::SETTINGS), old(&OLD_SETTINGS));
    assert_eq!(address(&layout::ERROR_LOG), 0x10DF_2000..0x10DF_6000);
    assert_eq!(layout::PARTITION.end, 0x100_0000);
    assert_eq!(layout::PARTITION.len() as u32, layout::SETTINGS.end);
}

#[test]
#[req("NVM-02", "NVM-08")]
fn settings_and_history_survive_the_update_to_an_error_log() {
    run(async {
        // Firmware without an error log
        let old = RamFlash::with_size(OLD_SETTINGS.end);
        let mut storage = Storage::new();
        storage.initialise(old.clone(), OLD_SETTINGS).await;
        for key in 0..12 {
            let value = StoredDataValue::UInt(key.into());
            storage.save_key_value_pair(key, value).await.unwrap();
        }
        for (log, count) in [(OLD_LOG, 200), (OLD_FORMER_LOG, 20)] {
            let log = log_config(log);
            for n in 0..count {
                storage.write_log_data(&log, &[n; 40]).await.unwrap();
            }
        }
        let old = old.contents();

        // The update. The sectors before the old partition were never used
        let new_bytes = (OLD_PARTITION - FLASH_START - layout::PARTITION.start) as usize;
        let mut contents = vec![0xFF; new_bytes];
        contents.extend(&old);
        let flash = RamFlash::with_contents(contents);
        let mut storage = Storage::new();
        storage.initialise(flash.clone(), layout::SETTINGS).await;
        let storage = SharedStorage::new(storage);
        let log = SharedErrorLog::new();
        load_error_log(&storage, &layout::ERROR_LOG, &log).await;
        log.read_clock(clock());
        log.happen(SCALE);
        store_errors(&storage, &layout::ERROR_LOG, &log).await;
        log.clear();
        store_errors(&storage, &layout::ERROR_LOG, &log).await;

        let contents = flash.contents();
        assert!(contents[..new_bytes].iter().any(|byte| *byte != 0xFF));
        assert!(contents[new_bytes..] == old, "stored data has changed");
        let mut storage = storage.lock().await;
        for key in 0..12 {
            let value = storage.read_key_value_pair(key).await.unwrap();
            assert_eq!(value, Some(StoredDataValue::UInt(key.into())));
        }
        for (log, expected) in [
            (layout::CONSUMPTION_LOG, 200),
            (layout::FORMER_CONSUMPTION_LOG, 20),
        ] {
            let mut count = 0;
            let check = async |record: &LogRecord| {
                assert_eq!(record.data(), [count; 40]);
                count += 1;
                ControlFlow::Continue(())
            };
            storage.read_log(&log_config(log), check).await.unwrap();
            assert_eq!(count, expected);
        }
    });
}
