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

//! Each thing that HT-12 looks for in the history.

use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use smartcoaster_on_target::records::{Record, Written, check};

const DAYS: i64 = 30;

fn noon() -> NaiveDateTime {
    let day = NaiveDate::from_ymd_opt(2030, 6, 10).unwrap();
    day.and_hms_opt(12, 0, 0).unwrap()
}

/// 31 days of records up to a minute before noon were written, from noon on. Then came a drink of 100 ml at 12:03:30.
fn written() -> Written {
    let last = noon() - TimeDelta::minutes(1);
    Written {
        first: last - TimeDelta::days(DAYS + 1),
        last,
        begun: noon(),
        drink: 100.0,
        now: noon() + TimeDelta::minutes(5),
    }
}

fn record(time: NaiveDateTime, drink: f64) -> Record {
    Record { time, drink }
}

/// The last 30 days of them, and what the coaster added.
fn history() -> Vec<Record> {
    let last = written().last;
    let minutes = (0..=DAYS * 24 * 60).rev();
    let mut records: Vec<_> = minutes
        .map(|minutes| record(last - TimeDelta::minutes(minutes), 0.0))
        .collect();
    for (seconds, drink) in [
        (10, 0.0),
        (70, 0.0),
        (130, 0.0),
        (190, 0.0),
        (210, 100.1),
        (250, 0.0),
    ] {
        records.push(record(noon() + TimeDelta::seconds(seconds), drink));
    }
    records
}

fn problems(change: impl FnOnce(&mut Vec<Record>)) -> String {
    let mut records = history();
    change(&mut records);
    check(&records, &written()).err().unwrap_or_default()
}

#[test]
fn a_whole_history_is_right() {
    let kept = check(&history(), &written());
    assert_eq!(kept, Ok(DAYS as usize * 24 * 60 + 1));
}

#[test]
fn a_record_line_is_understood() {
    let line = "time=2030-06-10T12:00:00 drink=100.1 total=250.3";
    let read = Record::parse(line).unwrap();
    assert_eq!(read, record(noon(), 100.1));
    for wrong in [
        "",
        "time=noon drink=0.0 total=0.0",
        "time=2030-06-10T12:00:00 total=0.0",
    ] {
        assert!(Record::parse(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn each_fault_is_found() {
    assert_eq!(problems(Vec::clear), "no record is left");
    let gap = problems(|records| {
        records.remove(1000);
    });
    assert_eq!(gap, "2030-05-12T04:40:00 comes after 2030-05-12T04:38:00");
    let end = problems(|records| {
        records.remove(DAYS as usize * 24 * 60);
    });
    assert_eq!(end, "the last record that was written is not there");
    let full = problems(|records| {
        let mut all: Vec<_> = (0..=(DAYS + 1) * 24 * 60)
            .map(|minutes| record(written().first + TimeDelta::minutes(minutes), 0.0))
            .collect();
        all.extend(records.drain(DAYS as usize * 24 * 60 + 1..));
        *records = all;
    });
    assert_eq!(
        full,
        "the oldest record is still there, so the log was not full"
    );
}

#[test]
fn it_must_hold_28_days() {
    let minutes_too_many = 2 * 24 * 60;
    assert_eq!(
        problems(|records| drop(records.drain(..minutes_too_many))),
        ""
    );
    let short = problems(|records| drop(records.drain(..=minutes_too_many)));
    assert_eq!(short, "the records go back only 27.999 days");
}

#[test]
fn the_coaster_must_add_a_record_each_minute_and_for_the_drink() {
    let own = DAYS as usize * 24 * 60 + 1;
    let gap = problems(|records| {
        records.remove(own + 1);
    });
    assert_eq!(
        gap,
        "no record from 2030-06-10T12:00:10 to 2030-06-10T12:02:10"
    );
    let end = problems(|records| {
        records.pop();
        records.pop();
        records.push(record(noon() + TimeDelta::seconds(210), 100.0));
    });
    assert_eq!(
        end,
        "no record from 2030-06-10T12:03:30 to 2030-06-10T12:05:00"
    );
    let start = problems(|records| drop(records.drain(own..own + 2)));
    assert_eq!(
        start,
        "no record from 2030-06-10T12:00:00 to 2030-06-10T12:02:10"
    );
    let only_the_last = problems(|records| drop(records.drain(own..own + 4)));
    assert_eq!(
        only_the_last,
        "no record from 2030-06-10T12:00:00 to 2030-06-10T12:03:30"
    );
    let none = problems(|records| records.truncate(own));
    assert_eq!(none, "the coaster added no record of its own");
    for (drink, expected) in [
        (100.3, "the drinks in the log are [100.3], not 100.0"),
        (0.0, "the drinks in the log are [], not 100.0"),
    ] {
        assert_eq!(problems(|records| records[own + 4].drink = drink), expected);
    }
}
