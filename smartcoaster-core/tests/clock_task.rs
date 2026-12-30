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
//! The time is shared through `static`s, so each test begins with `clean_start`.

mod common;

use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use common::{run_slowly, wait_ms};
use ds323x::DateTimeAccess;
use embassy_futures::select::select;
use embassy_time::Instant;
use smartcoaster_core::rtc::accessor::{RtcAccessor, set_date_time};
use smartcoaster_core::rtc::control::RtcControl;
use smartcoaster_core::rtc::signal::{RTC_SET_TIME, RTC_TIME_UPDATE};
use smartcoaster_test_macros::req;
use std::cell::{Cell, RefCell};

/// Forgets the time and any change to it. Call it inside `run_slowly`, so that no other test is running.
fn clean_start() {
    RTC_TIME_UPDATE.sender().clear();
    RTC_SET_TIME.reset();
}

fn nine_o_clock() -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
    date.and_hms_opt(9, 0, 0).unwrap()
}

/// Goes forward by one second each time it is read, so that every reading is different
struct Chip {
    time: Cell<NaiveDateTime>,
    times_set: RefCell<Vec<NaiveDateTime>>,
    broken: Cell<bool>,
}

impl Chip {
    fn new(time: NaiveDateTime) -> Self {
        Self {
            time: Cell::new(time),
            times_set: RefCell::default(),
            broken: Cell::new(false),
        }
    }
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
    let start = nine_o_clock();
    let chip = Chip::new(start);
    let mut control = RtcControl::new(&chip); // reads the chip once

    run_slowly(async {
        select(control.run(), async {
            clean_start();
            let mut updates = RTC_TIME_UPDATE.receiver().unwrap();
            let mut accessor = RtcAccessor::new().unwrap();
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
            let new_time = start + TimeDelta::minutes(570);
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
        })
        .await;
    });
}

#[test]
#[req("TIM-01")]
fn no_time_is_sent_until_the_chip_can_be_read() {
    let chip = Chip::new(nine_o_clock());
    chip.broken.set(true);
    let mut control = RtcControl::new(&chip);
    let script = async {
        clean_start();
        let mut updates = RTC_TIME_UPDATE.receiver().unwrap();
        wait_ms(5000).await;
        assert_eq!(updates.try_changed(), None);

        chip.broken.set(false);
        wait_ms(1100).await;
        let expected = nine_o_clock() + TimeDelta::seconds(1);
        assert_eq!(updates.try_changed(), Some(expected));
    };
    run_slowly(select(control.run(), script));
}

#[test]
#[req("TIM-02")]
fn later_of_two_changes_in_a_second_is_used() {
    let chip = Chip::new(nine_o_clock());
    let mut control = RtcControl::new(&chip);
    let later = nine_o_clock() + TimeDelta::days(2);
    let script = async {
        clean_start();
        let mut accessor = RtcAccessor::new().unwrap();
        wait_ms(1100).await;
        set_date_time(nine_o_clock() + TimeDelta::days(1));
        wait_ms(300).await;
        set_date_time(later);
        wait_ms(1000).await;
        assert_eq!(*chip.times_set.borrow(), [later]);
        assert_eq!(accessor.get_date_time(), later + TimeDelta::seconds(1));
    };
    run_slowly(select(control.run(), script));
}

#[test]
#[req("TIM-01")]
fn every_user_of_the_time_gets_each_second() {
    let chip = Chip::new(nine_o_clock());
    let mut control = RtcControl::new(&chip); // reads the chip once
    let script = async {
        clean_start();
        // As many as there is room for
        let mut users: Vec<_> = (0..5).map(|_| RtcAccessor::new().unwrap()).collect();
        assert!(RtcAccessor::new().is_err());
        for second in 2..5 {
            let started = Instant::now();
            for user in &mut users {
                let expected = nine_o_clock() + TimeDelta::seconds(second);
                assert_eq!(user.wait_for_next_second().await, expected);
            }
            let waited = started.elapsed().as_millis();
            assert!((990..=1010).contains(&waited), "{waited} ms");
        }
    };
    run_slowly(select(control.run(), script));
}
