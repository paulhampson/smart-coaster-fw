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

//! UT-ERR: what the error log keeps, and when. NVM-08.

use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use embassy_time::{Duration, Instant};
use smartcoaster_core::storage::error_log::{CAPACITY, ErrorEnd, ErrorKind, ErrorLog, LoggedError};
use smartcoaster_test_macros::req;

const SCALE: ErrorKind = ErrorKind::ScaleNotAnswering;
const SETTING: ErrorKind = ErrorKind::SettingNotSaved;
const HOUR: u64 = 3600;

/// So long after the start of the processor
fn after(seconds: u64) -> Instant {
    Instant::MIN + Duration::from_secs(seconds)
}

/// The time on the clock then, if it was noon at the start
fn clock(seconds: u64) -> NaiveDateTime {
    let noon = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    noon.and_hms_opt(12, 0, 0).unwrap() + TimeDelta::seconds(seconds as i64)
}

/// A log that has read the clock at the start.
fn log() -> ErrorLog {
    let mut log = ErrorLog::new();
    log.read_clock(clock(0), after(0));
    log
}

fn errors(log: &ErrorLog) -> Vec<LoggedError> {
    log.newest_first().collect()
}

fn error(number: u32, kind: ErrorKind, first: u64, end: u64, count: u16) -> LoggedError {
    LoggedError {
        number,
        kind: Some(kind),
        first: Some(clock(first)),
        end: ErrorEnd::At(clock(end)),
        count,
    }
}

#[test]
#[req("NVM-08")]
fn an_error_has_its_start_and_end() {
    let mut log = log();
    assert_eq!(errors(&log), []);
    log.end(SCALE, after(5));
    assert_eq!(errors(&log), [], "the end of an error that never began");

    // Every failed reading is reported
    for seconds in 10..20 {
        log.start(SCALE, after(seconds));
        let lasting = LoggedError {
            end: ErrorEnd::Now,
            ..error(1, SCALE, 10, 0, 1)
        };
        assert_eq!(errors(&log), [lasting]);
    }
    // And so is every one that works
    for seconds in 20..30 {
        log.end(SCALE, after(seconds));
        assert_eq!(errors(&log), [error(1, SCALE, 10, 20, 1)]);
    }
}

#[test]
#[req("NVM-08")]
fn an_error_of_a_moment_ends_at_once() {
    let mut log = log();
    log.happen(SETTING, after(10));
    assert_eq!(errors(&log), [error(1, SETTING, 10, 10, 1)]);
    log.happen(SETTING, after(70));
    assert_eq!(errors(&log), [error(1, SETTING, 10, 70, 2)]);
}

#[test]
#[req("NVM-08")]
fn the_same_error_within_an_hour_adds_to_its_entry() {
    let mut log = log();
    log.start(SCALE, after(10));
    // The hour begins when the error ends
    log.end(SCALE, after(3 * HOUR));
    log.start(SCALE, after(4 * HOUR));
    assert_eq!(errors(&log)[0].end, ErrorEnd::Now);
    log.end(SCALE, after(4 * HOUR + 5));
    assert_eq!(errors(&log), [error(1, SCALE, 10, 4 * HOUR + 5, 2)]);

    log.start(SCALE, after(5 * HOUR + 6));
    log.end(SCALE, after(5 * HOUR + 7));
    assert_eq!(
        errors(&log),
        [
            error(2, SCALE, 5 * HOUR + 6, 5 * HOUR + 7, 1),
            error(1, SCALE, 10, 4 * HOUR + 5, 2)
        ]
    );
}

#[test]
#[req("NVM-08")]
fn a_change_of_the_clock_does_not_matter_to_the_hour() {
    let mut log = log();
    log.happen(SETTING, after(10));
    let next_day = clock(24 * HOUR);
    log.read_clock(next_day, after(20));
    log.happen(SETTING, after(30));
    let [error] = errors(&log)[..] else {
        panic!("{:?}", errors(&log))
    };
    assert_eq!(error.first, Some(clock(10)));
    assert_eq!(error.end, ErrorEnd::At(next_day + TimeDelta::seconds(10)));
    assert_eq!(error.count, 2);
}

#[test]
#[req("NVM-08")]
fn errors_of_different_kinds_have_their_own_entries() {
    use ErrorKind::*;
    let kinds = [
        ScaleNotAnswering,
        CalibrationFailed,
        ClockNotAnswering,
        ClockNotSet,
        DisplayNotAnswering,
        SettingNotSaved,
        DrinkLogNotWritten,
        DrinkLogNotRead,
    ];
    let mut log = log();
    for round in 0..3 {
        for (kind, seconds) in kinds.into_iter().zip(1..) {
            log.happen(kind, after(round * 60 + seconds));
        }
    }
    let expected = (1..=8).rev().map(|n| {
        let seconds = u64::from(n);
        let kind = kinds[n as usize - 1];
        error(n, kind, seconds, 120 + seconds, 3)
    });
    assert_eq!(errors(&log), expected.collect::<Vec<_>>());
}

#[test]
#[req("NVM-08")]
fn the_newest_hundred_are_kept() {
    let mut log = log();
    let time = |n: u32| u64::from(n) * 2 * HOUR;
    for n in 1..=250 {
        log.happen(SETTING, after(time(n)));
        let oldest = n.saturating_sub(CAPACITY as u32) + 1;
        let expected = (oldest..=n).rev();
        let expected = expected.map(|n| error(n, SETTING, time(n), time(n), 1));
        assert_eq!(errors(&log), expected.collect::<Vec<_>>());
    }
    assert_eq!(errors(&log).len(), 100);
}

#[test]
#[req("NVM-08")]
fn the_count_stops_at_its_limit() {
    let mut log = log();
    for n in 0..70_000 {
        log.happen(SETTING, after(n));
    }
    assert_eq!(errors(&log), [error(1, SETTING, 0, 69_999, u16::MAX)]);
}

#[test]
#[req("NVM-08")]
fn clearing_removes_every_error() {
    let mut log = log();
    log.happen(SETTING, after(10));
    log.start(SCALE, after(20));
    log.clear();
    assert_eq!(errors(&log), []);
    // The end of an error that has been cleared is not news
    log.end(SCALE, after(30));
    assert_eq!(errors(&log), []);
    log.happen(SETTING, after(40));
    assert_eq!(errors(&log), [error(3, SETTING, 40, 40, 1)]);
}

#[test]
#[req("NVM-08")]
fn an_error_that_lasts_is_logged_again_after_clearing() {
    let mut log = log();
    log.start(SCALE, after(10));
    log.clear();
    log.start(SCALE, after(20));
    log.end(SCALE, after(25));
    assert_eq!(errors(&log), [error(2, SCALE, 20, 25, 1)]);
}

#[test]
#[req("NVM-08")]
fn times_from_before_the_clock_is_read_are_worked_out() {
    let mut log = ErrorLog::new();
    log.start(SCALE, after(1));
    log.end(SCALE, after(2));
    log.happen(SETTING, after(3));
    assert!(errors(&log).iter().all(|error| error.first.is_none()));
    assert!(errors(&log).iter().all(|e| e.end == ErrorEnd::NotKnown));
    log.read_clock(clock(4), after(4));
    assert_eq!(
        errors(&log),
        [error(2, SETTING, 3, 3, 1), error(1, SCALE, 1, 2, 1)]
    );
}

#[test]
#[req("NVM-08")]
fn a_time_stays_unknown_if_the_clock_does_not_answer() {
    let clock_error = ErrorKind::ClockNotAnswering;
    let mut log = ErrorLog::new();
    log.start(clock_error, after(1));
    log.happen(SETTING, after(8));
    log.read_clock(clock(10), after(10));
    log.end(clock_error, after(10));
    let not_known = |number, kind, end| LoggedError {
        number,
        kind: Some(kind),
        first: None,
        end,
        count: 1,
    };
    assert_eq!(
        errors(&log),
        [
            not_known(2, SETTING, ErrorEnd::NotKnown),
            not_known(1, clock_error, ErrorEnd::At(clock(10))),
        ]
    );
}

#[test]
#[req("NVM-08")]
fn time_goes_on_if_the_clock_fails_later() {
    let mut log = log();
    log.read_clock(clock(60), after(60));
    log.happen(SETTING, after(1000));
    assert_eq!(errors(&log), [error(1, SETTING, 1000, 1000, 1)]);
}

#[test]
#[req("NVM-08")]
fn a_clock_that_has_lost_its_date_does_no_harm() {
    let year = |year| NaiveDate::from_ymd_opt(year, 1, 1).unwrap();
    for (year, is_known) in [
        (year(1970), false),
        (year(2000), true),
        (year(2099), true),
        (year(2200), false),
    ] {
        let time = year.and_hms_opt(0, 0, 0).unwrap();
        let mut log = ErrorLog::new();
        log.read_clock(time, after(0));
        log.happen(SETTING, after(0));
        let error = errors(&log)[0];
        assert_eq!(error.first, is_known.then_some(time));
        let end = if is_known {
            ErrorEnd::At(time)
        } else {
            ErrorEnd::NotKnown
        };
        assert_eq!(error.end, end);
    }
}
