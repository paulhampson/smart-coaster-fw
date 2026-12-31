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

//! The drink monitor's calculations. They depend only on their arguments: no tasks, channels or clock.

use chrono::{NaiveDateTime, NaiveTime, TimeDelta, Timelike};

/// The shortest time that a rate is worked out over
const MINIMUM_HOURS: f32 = 1.0;

/// Volume in ml drunk between two placements of the vessel, from its weight in grams each time. A refill gives 0.
pub fn drink_volume(placed_before: f32, placed_now: f32) -> f32 {
    f32::max(0.0, placed_before - placed_now)
}

/// Midnight at the start of the day.
pub fn start_of_day(now: NaiveDateTime) -> NaiveDateTime {
    NaiveDateTime::from(now.date())
}

/// The time from which drinks count towards the last hour.
pub fn last_hour_start(now: NaiveDateTime) -> NaiveDateTime {
    now - TimeDelta::hours(1)
}

/// The day's total, or 0 if it was counted from a time other than the start of today.
pub fn total_for_today(total: f32, counted_from: NaiveDateTime, now: NaiveDateTime) -> f32 {
    if counted_from == start_of_day(now) {
        total
    } else {
        0.0
    }
}

/// Whether a record was written while the clock had a wrong, later date.
///
/// A record up to a day ahead is not taken as wrong. Setting the clock back for daylight saving time, or for another time
/// zone, puts the drinks of the last hours ahead of it.
pub fn is_from_wrong_date(timestamp: NaiveDateTime, now: NaiveDateTime) -> bool {
    timestamp - now > TimeDelta::days(1)
}

/// The day's total after one more record of the day from the log, oldest first. `total` is what the records before it
/// give, `drink` is the drink in the record, and `total_in_record` is the day's total when it was written.
///
/// The total in the record includes drinks that are no longer in the log. It can also be too low: the first record after
/// a restart is written before the total is restored.
pub fn total_with_record(total: f32, drink: f32, total_in_record: f32) -> f32 {
    f32::max(total + drink, total_in_record)
}

/// Average consumption in ml per hour since midnight. In the first hour of the day, a whole hour is used, because the
/// rate would otherwise be too high to mean anything.
pub fn day_average_rate(total: f32, now: NaiveTime) -> f32 {
    let elapsed_hours = now.num_seconds_from_midnight() as f32 / 3600.0;
    total / f32::max(elapsed_hours, MINIMUM_HOURS)
}

/// Hours until the target time, in whole minutes. At least 1, also after the target time.
pub fn hours_left(now: NaiveTime, target_time: NaiveTime) -> f32 {
    let time_left = target_time - now;
    f32::max(time_left.num_minutes() as f32 / 60.0, MINIMUM_HOURS)
}

/// The rate in ml per hour that reaches the daily target in the hours left. 0 once the target is met.
pub fn required_rate(daily_target: u32, total: f32, hours_left: f32) -> f32 {
    f32::max(0.0, (daily_target as f32 - total) / hours_left)
}
