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

//! UT-CALC: the drink monitor's calculations. MON-03 to MON-08, TGT-04, SYS-08.

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use proptest::prelude::*;
use smartcoaster_core::drink_monitor::calculations::{
    day_average_rate, drink_volume, hours_left, is_from_wrong_date, last_hour_start, required_rate,
    start_of_day, total_for_today, total_with_record,
};
use smartcoaster_test_macros::req;

const MAXIMUM_DAILY_TARGET: u32 = 10_000;

fn at(hour: u32, minute: u32, second: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(hour, minute, second).unwrap()
}

fn on(year: i32, month: u32, day: u32, time: NaiveTime) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(year, month, day)
        .unwrap()
        .and_time(time)
}

fn times() -> impl Strategy<Value = NaiveTime> {
    (0..24 * 60 * 60u32)
        .prop_map(|second| NaiveTime::from_num_seconds_from_midnight_opt(second, 0).unwrap())
}

/// The last second of a day and the first of the next, at each kind of boundary
fn midnights() -> [(NaiveDateTime, NaiveDateTime); 5] {
    let midnight = |before: (i32, u32, u32), after: (i32, u32, u32)| {
        (
            on(before.0, before.1, before.2, at(23, 59, 59)),
            on(after.0, after.1, after.2, at(0, 0, 0)),
        )
    };
    [
        midnight((2026, 12, 29), (2026, 12, 30)),
        midnight((2026, 11, 30), (2026, 12, 1)),
        midnight((2026, 12, 31), (2027, 1, 1)),
        midnight((2027, 2, 28), (2027, 3, 1)),
        midnight((2028, 2, 28), (2028, 2, 29)),
    ]
}

#[test]
#[req("MON-03", "SYS-08")]
fn lost_weight_is_a_drink() {
    assert_eq!(drink_volume(500.0, 350.0), 150.0);
    assert_eq!(drink_volume(500.0, 500.0), 0.0);
}

#[test]
#[req("MON-04", "SYS-08")]
fn gained_weight_is_a_refill() {
    assert_eq!(drink_volume(350.0, 600.0), 0.0);
}

#[test]
#[req("MON-06", "SYS-08")]
fn day_average_uses_the_hours_since_midnight() {
    assert_eq!(day_average_rate(600.0, at(6, 0, 0)), 100.0);
    assert_eq!(day_average_rate(600.0, at(7, 30, 0)), 80.0);
    assert_eq!(day_average_rate(0.0, at(12, 0, 0)), 0.0);
}

#[test]
#[req("MON-06", "SYS-08")]
fn day_average_uses_at_least_an_hour() {
    for time in [at(0, 0, 0), at(0, 0, 1), at(0, 59, 59), at(1, 0, 0)] {
        assert_eq!(day_average_rate(250.0, time), 250.0, "{time}");
    }
    assert!(day_average_rate(250.0, at(1, 1, 0)) < 250.0);
}

#[test]
#[req("MON-07", "SYS-08")]
fn last_hour_starts_an_hour_ago() {
    let now = on(2026, 12, 30, at(10, 15, 20));
    assert_eq!(last_hour_start(now), on(2026, 12, 30, at(9, 15, 20)));

    // It does not stop at midnight, as the day's total does
    for (_, midnight) in midnights() {
        let expected = midnight.date().pred_opt().unwrap().and_time(at(23, 0, 0));
        assert_eq!(last_hour_start(midnight), expected);
    }
}

#[test]
#[req("MON-05", "SYS-08")]
fn total_is_reset_when_the_day_changes() {
    for (before, after) in midnights() {
        let counted_from = start_of_day(before);
        assert_eq!(counted_from, before.date().and_time(at(0, 0, 0)));
        assert_eq!(total_for_today(800.0, counted_from, before), 800.0);
        assert_eq!(total_for_today(800.0, counted_from, counted_from), 800.0);

        assert_eq!(start_of_day(after), after);
        assert_eq!(total_for_today(800.0, counted_from, after), 0.0);
    }
}

#[test]
#[req("MON-05", "SYS-08")]
fn total_is_reset_when_the_clock_is_set_to_another_day() {
    let counted_from = start_of_day(on(2026, 12, 30, at(12, 0, 0)));
    for now in [
        on(2025, 12, 30, at(12, 0, 0)),
        on(2026, 12, 29, at(12, 0, 0)),
        on(2027, 1, 30, at(12, 0, 0)),
    ] {
        assert_eq!(total_for_today(800.0, counted_from, now), 0.0, "{now}");
    }
}

#[test]
#[req("MON-07", "MON-08", "SYS-08")]
fn only_records_more_than_a_day_ahead_are_from_a_wrong_date() {
    for (now, next_day) in midnights() {
        let day_later = now + TimeDelta::days(1);
        for good in [now - TimeDelta::days(30), now, next_day, day_later] {
            assert!(!is_from_wrong_date(good, now), "{good} at {now}");
        }
        assert!(is_from_wrong_date(day_later + TimeDelta::seconds(1), now));
    }
}

/// Each case is the total so far, then the drink and the total in the record
#[test]
#[req("MON-08", "SYS-08")]
fn total_is_restored_from_each_record() {
    // Nothing is missing from the log
    assert_eq!(total_with_record(300.0, 200.0, 500.0), 500.0);
    // Earlier drinks are no longer in the log
    assert_eq!(total_with_record(0.0, 200.0, 1100.0), 1100.0);
    // The first record after a restart is written before the total is restored
    assert_eq!(total_with_record(1100.0, 0.0, 0.0), 1100.0);
    // A drink before the total was restored
    assert_eq!(total_with_record(1100.0, 150.0, 150.0), 1250.0);
}

#[test]
#[req("TGT-04", "SYS-08")]
fn hours_left_before_the_target_time() {
    assert_eq!(hours_left(at(10, 0, 0), at(20, 0, 0)), 10.0);
    assert_eq!(hours_left(at(18, 30, 0), at(20, 0, 0)), 1.5);
    assert_eq!(hours_left(at(0, 0, 0), at(23, 59, 0)), 23.0 + 59.0 / 60.0);
}

#[test]
#[req("TGT-04", "SYS-08")]
fn hours_left_is_at_least_one() {
    let target = at(20, 0, 0);
    // From the target time until midnight it is also 1, so all that is left stays due
    for now in [
        at(19, 0, 0),
        at(19, 0, 1),
        at(19, 59, 59),
        target,
        at(20, 0, 1),
        at(23, 59, 59),
    ] {
        assert_eq!(hours_left(now, target), 1.0, "{now}");
    }
    assert!(hours_left(at(18, 59, 0), target) > 1.0);
}

#[test]
#[req("TGT-04", "SYS-08")]
fn required_rate_is_what_remains_for_each_hour() {
    assert_eq!(required_rate(2000, 500.0, 10.0), 150.0);
    assert_eq!(required_rate(2000, 0.0, 1.0), 2000.0);
    assert_eq!(required_rate(MAXIMUM_DAILY_TARGET, 0.0, 1.0), 10_000.0);
}

#[test]
#[req("TGT-04", "SYS-08")]
fn nothing_is_required_once_the_target_is_met() {
    assert_eq!(required_rate(2000, 2000.0, 5.0), 0.0);
    assert_eq!(required_rate(2000, 2500.0, 5.0), 0.0);
    assert_eq!(required_rate(0, 0.0, 5.0), 0.0);
    assert_eq!(required_rate(0, 300.0, 1.0), 0.0);
}

proptest! {
    #[test]
    #[req("MON-03", "MON-04", "MON-05", "SYS-08")]
    fn total_never_goes_down_within_a_day(
        weights in prop::collection::vec(0.0..5000.0f32, 2..50),
        mut times in prop::collection::vec(times(), 50),
    ) {
        times.sort();
        let date = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let counted_from = start_of_day(date.and_time(times[0]));
        let mut total = 0.0;
        for (placed, time) in weights.windows(2).zip(times) {
            let kept = total_for_today(total, counted_from, date.and_time(time));
            prop_assert_eq!(kept, total);
            let new_total = kept + drink_volume(placed[0], placed[1]);
            prop_assert!(new_total >= total);
            total = new_total;
        }
    }

    #[test]
    #[req("MON-06", "SYS-08")]
    fn day_average_is_never_more_than_the_total(total in 0.0..20_000.0f32, now in times()) {
        let rate = day_average_rate(total, now);
        prop_assert!(rate <= total);
        prop_assert!(rate >= total / 24.0);
    }

    #[test]
    #[req("TGT-04", "SYS-08")]
    fn required_rate_reaches_the_target(
        target in 0..=MAXIMUM_DAILY_TARGET,
        total in 0.0..20_000.0f32,
        now in times(),
        target_time in times(),
    ) {
        let hours = hours_left(now, target_time);
        prop_assert!((1.0..24.0).contains(&hours));

        let remaining = (target as f32 - total).max(0.0);
        let rate = required_rate(target, total, hours);
        prop_assert!((0.0..=target as f32).contains(&rate));
        prop_assert!((rate * hours - remaining).abs() <= 0.01);
    }
}
