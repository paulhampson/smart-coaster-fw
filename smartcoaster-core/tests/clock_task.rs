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

//! CT-RTC: the clock task with a fake clock chip. TIM-01, TIM-02.
//!
//! One test only, because the time is shared through a `static`.

mod common;

use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use common::{run_slowly, wait_ms};
use ds323x::DateTimeAccess;
use embassy_futures::select::select;
use smartcoaster_core::rtc::accessor::{RtcAccessor, set_date_time};
use smartcoaster_core::rtc::control::RtcControl;
use smartcoaster_core::rtc::signal::RTC_TIME_UPDATE;
use smartcoaster_test_macros::req;
use std::cell::{Cell, RefCell};

/// Goes forward by one second each time it is read, so that every reading is different
struct Chip {
    time: Cell<NaiveDateTime>,
    times_set: RefCell<Vec<NaiveDateTime>>,
    broken: Cell<bool>,
}

#[derive(Debug)]
struct ChipError;

impl DateTimeAccess for &Chip {
    type Error = ChipError;

    fn datetime(&mut self) -> Result<NaiveDateTime, ChipError> {
        if self.broken.get() {
            return Err(ChipError);
        }
        self.time.set(self.time.get() + TimeDelta::seconds(1));
        Ok(self.time.get())
    }

    fn set_datetime(&mut self, time: &NaiveDateTime) -> Result<(), ChipError> {
        if self.broken.get() {
            return Err(ChipError);
        }
        self.times_set.borrow_mut().push(*time);
        self.time.set(*time);
        Ok(())
    }
}

#[test]
#[req("TIM-01", "TIM-02")]
fn time_is_shared_each_second_and_can_be_set() {
    let date = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
    let start = date.and_hms_opt(9, 0, 0).unwrap();
    let chip = Chip {
        time: Cell::new(start),
        times_set: RefCell::default(),
        broken: Cell::new(false),
    };
    let mut control = RtcControl::new(&chip); // reads the chip once
    let mut updates = RTC_TIME_UPDATE.receiver().unwrap();
    let mut accessor = RtcAccessor::new().unwrap();

    run_slowly(select(control.run(), async {
        wait_ms(900).await;
        assert_eq!(updates.try_changed(), None, "too early");

        for second in 2..5 {
            wait_ms(if second == 2 { 200 } else { 1000 }).await;
            let expected = start + TimeDelta::seconds(second);
            assert_eq!(updates.try_changed(), Some(expected));
            assert_eq!(updates.try_changed(), None, "sent twice");
            assert_eq!(accessor.get_date_time(), expected);
        }
        assert!(chip.times_set.borrow().is_empty());

        // Set the time, as the date and time screen does
        let new_time = date.and_hms_opt(18, 30, 0).unwrap();
        set_date_time(new_time);
        wait_ms(1000).await;
        assert_eq!(*chip.times_set.borrow(), [new_time]);
        assert_eq!(
            updates.try_changed(),
            Some(new_time + TimeDelta::seconds(1))
        );

        // A fault stops the updates, and the last time is kept
        chip.broken.set(true);
        set_date_time(start);
        wait_ms(3000).await;
        assert_eq!(updates.try_changed(), None);
        assert_eq!(accessor.get_date_time(), new_time + TimeDelta::seconds(1));

        chip.broken.set(false);
        wait_ms(1000).await;
        assert_eq!(
            updates.try_changed(),
            Some(new_time + TimeDelta::seconds(2))
        );
        assert_eq!(*chip.times_set.borrow(), [new_time]);
    }));
}
