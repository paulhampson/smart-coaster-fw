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

//! What the coaster must show after some drinks, worked out without its code.

use chrono::{NaiveDateTime, NaiveTime, TimeDelta};

/// In ml, for each drink. The coaster weighs in steps of 0.15 g
const DRINK_ERROR: f64 = 0.2;
/// `status` gives one digit after the point
const ROUNDING: f64 = 0.05;
/// The coaster works the rates out once a minute, which itself takes a moment
const OLDEST_RATE: TimeDelta = TimeDelta::seconds(62);
/// It counts the hours left in whole minutes
const MINUTE: TimeDelta = TimeDelta::minutes(1);

/// What was drunk and what is aimed for, in ml.
pub struct Day {
    pub drinks: Vec<(NaiveDateTime, f64)>,
    pub target: f64,
    pub target_time: NaiveTime,
}

/// What the coaster gives in daily mode.
#[derive(Clone, Copy)]
pub struct Figures {
    pub total: f64,
    pub last_hour: f64,
    pub day_rate: f64,
    pub target_rate: f64,
}

impl Day {
    /// Gives the greatest difference from what is right, or the first figure that is wrong.
    pub fn compare(&self, now: NaiveDateTime, figures: &Figures) -> Result<f64, String> {
        let midnight = now.date().and_time(NaiveTime::MIN);
        let total = self.since(midnight);
        let last_hour = self.since(now - TimeDelta::hours(1));
        let to_drink = (self.target - total).max(0.0);
        let average = |time: NaiveDateTime| total / hours(time - midnight);
        let required = |time: NaiveDateTime| to_drink / hours(self.target_time - time.time());
        let earliest = (now - OLDEST_RATE).max(midnight);

        let limit = ROUNDING + DRINK_ERROR * self.drinks.len() as f64;
        let mut greatest = 0.0_f64;
        for (name, value, [a, b]) in [
            ("total", figures.total, [total; 2]),
            ("last-hour", figures.last_hour, [last_hour; 2]),
            (
                "day-rate",
                figures.day_rate,
                [average(now), average(earliest)],
            ),
            (
                "target-rate",
                figures.target_rate,
                [required(earliest), required(now + MINUTE)],
            ),
        ] {
            let (least, most) = (a.min(b), a.max(b));
            let difference = (least - value).max(value - most).max(0.0);
            // Also if it is not a number
            if !value.is_finite() || difference > limit {
                let expected = if least == most {
                    format!("{least:.1}")
                } else {
                    format!("{least:.1} to {most:.1}")
                };
                return Err(format!("{name} is {value:.1}, not {expected}"));
            }
            greatest = greatest.max(difference);
        }
        Ok(greatest)
    }

    fn since(&self, time: NaiveDateTime) -> f64 {
        let drinks = self.drinks.iter().filter(|(at, _)| *at > time);
        // A sum of nothing would be -0
        drinks.fold(0.0, |sum, (_, ml)| sum + ml)
    }
}

/// At least one.
fn hours(time: TimeDelta) -> f64 {
    (time.num_seconds() as f64 / 3600.0).max(1.0)
}
