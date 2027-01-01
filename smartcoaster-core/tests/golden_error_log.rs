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

//! UI-SET, in part: the screens of the error log match their reference images, and the encoder goes through the errors.
//! NVM-08.
//!
//! The error log is a `static`, so the tests take turns in `with_log`.

mod common;

use chrono::{NaiveDate, NaiveDateTime};
use common::golden::{Golden, pixels};
use common::screens::{BUILD_INFO, Screens, with_screens};
use common::{MemorySettings, RamFlash, SharedStorage, Storage, run};
use embassy_sync::pubsub::PubSubChannel;
use embassy_time::{Duration, Instant};
use smartcoaster_core::application::application_state::{ApplicationState, ConfirmationId};
use smartcoaster_core::hmi::messaging::{UiActionChannel, UiRequestMessage};
use smartcoaster_core::hmi::screens::settings_screens::confirmation::ConfirmationScreen;
use smartcoaster_core::hmi::screens::settings_screens::error_log::ErrorLogScreen;
use smartcoaster_core::hmi::screens::{UiInput, UiInputHandler};
use smartcoaster_core::storage::error_log::store::load_error_log;
use smartcoaster_core::storage::error_log::{ERROR_LOG, ErrorKind, LoggedError};
use smartcoaster_core::storage::storage_manager::StorageManager;
use smartcoaster_test_macros::req;
use std::sync::{Mutex, PoisonError};

fn time(month: u32, day: u32, hour: u32, minute: u32) -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(2026, month, day).unwrap();
    date.and_hms_opt(hour, minute, 20).unwrap()
}

/// Seconds since 2000, as they are stored
fn stored(time: NaiveDateTime) -> [u8; 4] {
    let start = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap();
    let seconds = (time - start.and_hms_opt(0, 0, 0).unwrap()).num_seconds();
    (seconds as u32).to_le_bytes()
}

/// Calls `test` with the errors in the log that are in the design, and one more for each other kind.
fn with_log(test: impl FnOnce()) {
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);

    use ErrorKind::*;
    let now = time(12, 31, 14, 5);
    let moment = |kind, day, hour| {
        let time = time(12, day, hour, 47);
        (kind as u8, 1, time, Some(time))
    };
    // The newest first, without the one that still lasts
    let errors = [
        (ScaleNotAnswering as u8, 14, now, Some(time(12, 31, 14, 6))),
        (DisplayNotAnswering as u8, 1, time(12, 30, 9, 12), None),
        moment(SettingNotSaved, 30, 8),
        moment(CalibrationFailed, 29, 20),
        moment(ClockNotSet, 28, 7),
        moment(DrinkLogNotWritten, 27, 7),
        moment(DrinkLogNotRead, 26, 7),
        (250, 65535, time(1, 1, 0, 0), Some(time(12, 25, 23, 59))),
        moment(SettingNotSaved, 24, 7),
        moment(SettingNotSaved, 23, 7),
        moment(SettingNotSaved, 22, 7),
    ];
    run(async {
        let flash = RamFlash::with_size(0x6000);
        let mut storage = Storage::new();
        storage.initialise(flash, 0x4000..0x6000).await;
        for (number, (kind, count, first, last)) in (1_u32..).zip(errors.into_iter().rev()) {
            let mut entry = vec![kind, u8::from(last.is_some())];
            entry.extend(u16::to_le_bytes(count));
            entry.extend(number.to_le_bytes());
            entry.extend(stored(first));
            entry.extend(last.map_or([0xFF; 4], stored));
            let stored = storage.store_in_map(&(0..0x4000), number as u16, &entry);
            stored.await.unwrap();
        }
        ERROR_LOG.with(|log| *log = smartcoaster_core::storage::error_log::ErrorLog::new());
        load_error_log(&SharedStorage::new(storage), &(0..0x4000), &ERROR_LOG).await;
        ERROR_LOG.with(|log| {
            let start = Instant::MIN + Duration::from_secs(1);
            log.read_clock(now, start);
            log.start(ClockNotAnswering, start);
        });
    });
    test();
}

async fn press_keys(screens: &Screens, golden: &mut Golden, names: &[&str]) {
    for (index, name) in names.iter().enumerate() {
        if index > 0 {
            screens.input("+").await;
        }
        golden.add(*name, &screens.frame().await);
    }
}

#[test]
#[req("NVM-08")]
fn error_log_screens_match_their_references() {
    with_log(|| {
        let mut golden = Golden::new("error-log");
        with_screens(&MemorySettings::default(), BUILD_INFO, async |screens| {
            screens.state(ApplicationState::ErrorLog).await;
            let names = [
                "lasting",
                "ended",
                "end-not-known",
                "moment",
                "calibration",
                "clock-not-set",
                "drink-log-not-written",
                "drink-log-not-read",
                "unknown-kind",
            ];
            press_keys(&screens, &mut golden, &names).await;

            let clear = ApplicationState::ConfirmationScreen(ConfirmationId::ClearErrorLog);
            screens.state(clear).await;
            golden.add("clear-no", &screens.frame().await);
            screens.input("+").await;
            golden.add("clear-yes", &screens.frame().await);

            ERROR_LOG.clear();
            screens.state(ApplicationState::ErrorLog).await;
            let empty = screens.frame().await;
            golden.add("empty", &empty);
            screens.input("+-").await;
            ERROR_LOG.with(|log| log.happen(ErrorKind::ClockNotSet, Instant::now()));
            let is_shown = pixels(&screens.frame().await) != pixels(&empty);
            assert!(is_shown, "the first error is not shown");
        });
        golden.check();
    });
}

#[test]
#[req("NVM-08")]
fn the_encoder_goes_through_the_errors_and_stops_at_each_end() {
    with_log(|| {
        with_screens(&MemorySettings::default(), BUILD_INFO, async |screens| {
            screens.state(ApplicationState::ErrorLog).await;
            let newest = pixels(&screens.frame().await);
            let mut seen = vec![newest.clone()];
            for _ in 1..12 {
                screens.input("+").await;
                let screen = pixels(&screens.frame().await);
                assert!(!seen.contains(&screen), "turn {} does nothing", seen.len());
                seen.push(screen);
            }
            screens.input("+++").await;
            assert!(pixels(&screens.frame().await) == seen[11], "past the end");
            for earlier in seen.iter().rev().skip(1) {
                screens.input("-").await;
                assert!(pixels(&screens.frame().await) == *earlier);
            }
            screens.input("---").await;
            assert!(pixels(&screens.frame().await) == newest, "past the start");

            // It opens at the newest
            screens.input("+++").await;
            screens.state(ApplicationState::Settings).await;
            screens.state(ApplicationState::ErrorLog).await;
            assert!(pixels(&screens.frame().await) == newest);
        });
    });
}

#[test]
#[req("NVM-08")]
fn a_new_error_does_not_change_which_one_is_shown() {
    with_log(|| {
        with_screens(&MemorySettings::default(), BUILD_INFO, async |screens| {
            // Everything but the first row, which has the numbers
            let details = |screen: Vec<u8>| screen[128 * 10..].to_vec();
            screens.state(ApplicationState::ErrorLog).await;
            screens.input("+").await;
            let before = pixels(&screens.frame().await);
            ERROR_LOG.with(|log| log.happen(ErrorKind::ClockNotSet, Instant::now()));
            let after = pixels(&screens.frame().await);
            assert!(after != before, "it is the third error now");
            assert!(details(after) == details(before));
        });
    });
}

#[test]
#[req("NVM-08")]
fn names_fit_in_a_row() {
    with_log(|| {
        let errors: Vec<LoggedError> = ERROR_LOG.with(|log| log.newest_first().collect());
        let mut names: Vec<_> = errors.iter().map(|error| error.name()).collect();
        assert!(names.iter().all(|name| (1..=21).contains(&name.len())));
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 9, "{names:?}");
    });
}

/// What a screen asks for when the button is pressed, after these turns
fn requests_of(screen: &mut impl UiInputHandler, turns: usize) -> Vec<UiRequestMessage> {
    let channel: &'static UiActionChannel = Box::leak(Box::new(PubSubChannel::new()));
    let publisher = channel.publisher().unwrap();
    let mut requests = channel.subscriber().unwrap();
    for _ in 0..turns {
        run(screen.ui_input_handler(UiInput::EncoderClockwise, &publisher));
    }
    run(screen.ui_input_handler(UiInput::ButtonPress, &publisher));
    core::iter::from_fn(|| requests.try_next_message_pure()).collect()
}

#[test]
#[req("NVM-08", "BOOT-09")]
fn a_press_goes_back_to_the_settings() {
    let back = UiRequestMessage::ChangeState(ApplicationState::Settings);
    with_log(|| {
        for turns in [0, 2, 30] {
            assert_eq!(requests_of(&mut ErrorLogScreen::new(), turns), [back]);
        }
    });
    for confirmed in [
        UiRequestMessage::ClearErrorLog,
        UiRequestMessage::StartUpdateMode,
    ] {
        let screen = || ConfirmationScreen::new("", "", confirmed);
        assert_eq!(requests_of(&mut screen(), 0), [back]);
        assert_eq!(requests_of(&mut screen(), 1), [confirmed, back]);
    }
}
