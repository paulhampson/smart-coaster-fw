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

//! What must be in the history after HT-12 has filled it.

use chrono::{NaiveDateTime, TimeDelta};

/// A minute, and the time that it takes to read the log
const LONGEST_GAP: TimeDelta = TimeDelta::seconds(62);
/// How long the log must go back
const LEAST_DAYS: f64 = 28.0;
/// In ml, as in HT-05
const DRINK_ERROR: f64 = 0.25;

/// One line of `log dump`.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub time: NaiveDateTime,
    pub drink: f64,
}

impl Record {
    pub fn parse(line: &str) -> Result<Self, String> {
        let value = |name| {
            let mut pairs = line.split(' ').filter_map(|pair| pair.split_once('='));
            pairs.find(|(found, _)| *found == name).map(|(_, v)| v)
        };
        let time = value("time").and_then(|time| time.parse().ok());
        let drink = value("drink").and_then(|drink| drink.parse().ok());
        match (time, drink) {
            (Some(time), Some(drink)) => Ok(Self { time, drink }),
            _ => Err(format!("this is not a record: {line}")),
        }
    }
}

/// What the test did.
pub struct Written {
    /// The times of the first and the last record that it wrote, with one a minute in between
    pub first: NaiveDateTime,
    pub last: NaiveDateTime,
    /// The coaster's clock when the test began to write them. From then on the coaster adds its own
    pub begun: NaiveDateTime,
    /// The only drink, in ml. It came after all of them
    pub drink: f64,
    pub now: NaiveDateTime,
}

/// Gives how many of the records that the test wrote are left, or the first thing that is wrong.
pub fn check(records: &[Record], written: &Written) -> Result<usize, String> {
    let is_written = |record: &&Record| record.time <= written.last;
    let (filled, own): (Vec<_>, Vec<_>) = records.iter().partition(is_written);
    let (Some(oldest), Some(newest)) = (filled.first(), filled.last()) else {
        return Err("no record is left".into());
    };
    if oldest.time <= written.first {
        return Err("the oldest record is still there, so the log was not full".into());
    }
    for pair in filled.windows(2) {
        if pair[1].time - pair[0].time != TimeDelta::minutes(1) {
            let (before, after) = (pair[0].time, pair[1].time);
            return Err(format!("{after:?} comes after {before:?}"));
        }
    }
    if newest.time != written.last {
        return Err("the last record that was written is not there".into());
    }
    let days = (newest.time - oldest.time).num_minutes() as f64 / (24.0 * 60.0);
    if days < LEAST_DAYS {
        return Err(format!("the records go back only {days:.3} days"));
    }

    if own.is_empty() {
        return Err("the coaster added no record of its own".into());
    }
    let times = own.iter().map(|record| record.time).chain([written.now]);
    let mut before = written.begun;
    for time in times {
        if time - before > LONGEST_GAP {
            return Err(format!("no record from {before:?} to {time:?}"));
        }
        before = time;
    }
    let drinks = own.iter().map(|record| record.drink);
    let drinks: Vec<f64> = drinks.filter(|drink| *drink != 0.0).collect();
    let is_right = |drink: &f64| (drink - written.drink).abs() <= DRINK_ERROR;
    if drinks.len() != 1 || !drinks.iter().all(is_right) {
        let wanted = written.drink;
        return Err(format!(
            "the drinks in the log are {drinks:?}, not {wanted:.1}"
        ));
    }
    Ok(filled.len())
}
