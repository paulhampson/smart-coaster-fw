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

//! CT-RTC, in part: a clock that fails is reported to the error log, which has the time of the clock. NVM-08.
//!
//! The error log is a `static`, so each test begins with `clean_start`, inside `run_slowly`.

mod common;

use chrono::{NaiveDateTime, TimeDelta};
use common::errors::{clean_start, logged, noon, run_with};
use common::{run_slowly, wait_ms};
use ds323x::DateTimeAccess;
use smartcoaster_core::rtc::accessor::set_date_time;
use smartcoaster_core::rtc::control::RtcControl;
use smartcoaster_core::rtc::signal::RTC_TIME_UPDATE;
use smartcoaster_core::storage::error_log::{ERROR_LOG, ErrorKind};
use smartcoaster_test_macros::req;
use std::cell::Cell;

/// Gives the same time again and again
struct Chip<'a> {
    fails: &'a Cell<bool>,
    cannot_be_set: &'a Cell<bool>,
}

impl DateTimeAccess for Chip<'_> {
    type Error = &'static str;

    fn datetime(&mut self) -> Result<NaiveDateTime, Self::Error> {
        if self.fails.get() {
            return Err("no answer");
        }
        Ok(noon())
    }

    fn set_datetime(&mut self, _: &NaiveDateTime) -> Result<(), Self::Error> {
        if self.cannot_be_set.get() {
            return Err("no answer");
        }
        Ok(())
    }
}

#[test]
#[req("NVM-08")]
fn a_clock_that_does_not_answer_or_cannot_be_set() {
    run_slowly(async {
        RTC_TIME_UPDATE.sender().clear();
        clean_start();
        let (fails, cannot_be_set) = (Cell::new(true), Cell::new(false));
        // At the start already
        let mut task = RtcControl::new(Chip {
            fails: &fails,
            cannot_be_set: &cannot_be_set,
        });
        assert_eq!(logged(), [(ErrorKind::ClockNotAnswering, 1, None)]);
        run_with(task.run(), async {
            wait_ms(3500).await;
            assert_eq!(logged(), [(ErrorKind::ClockNotAnswering, 1, None)]);
            fails.set(false);
            wait_ms(1000).await;
            let [(ErrorKind::ClockNotAnswering, 1, Some(_))] = logged()[..] else {
                panic!("{:?}", logged())
            };

            ERROR_LOG.clear();
            set_date_time(noon());
            wait_ms(1000).await;
            assert_eq!(logged(), []);
            cannot_be_set.set(true);
            set_date_time(noon());
            wait_ms(1000).await;
            assert_eq!(logged(), [(ErrorKind::ClockNotSet, 1, Some(0))]);
        })
        .await;
    });
}

#[test]
#[req("NVM-08")]
fn errors_have_the_time_of_the_clock() {
    run_slowly(async {
        ERROR_LOG.clear();
        ERROR_LOG.read_clock(noon() - TimeDelta::days(500));
        let (fails, cannot_be_set) = (Cell::new(false), Cell::new(false));
        let mut task = RtcControl::new(Chip {
            fails: &fails,
            cannot_be_set: &cannot_be_set,
        });
        let first = || {
            ERROR_LOG.happen(ErrorKind::SettingNotSaved);
            let first = ERROR_LOG.with(|log| log.newest_first().next().unwrap().first);
            ERROR_LOG.clear();
            first
        };
        assert_eq!(first(), Some(noon()), "after the first reading");
        ERROR_LOG.read_clock(noon() - TimeDelta::days(500));
        run_with(task.run(), async {
            wait_ms(1100).await;
            assert_eq!(first(), Some(noon()), "after a later one");
        })
        .await;
    });
}
