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

//! Each limit of HT-05 and HT-06, just inside it and just outside it.

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use smartcoaster_on_target::figures::{Day, Figures};

fn at(hour: u32, minute: u32) -> NaiveDateTime {
    let day = NaiveDate::from_ymd_opt(2030, 6, 10).unwrap();
    day.and_hms_opt(hour, minute, 0).unwrap()
}

/// 150 ml at 10:10 and 200 ml at 10:50, of 2000 ml until 20:00.
fn day() -> Day {
    Day {
        drinks: vec![(at(10, 10), 150.0), (at(10, 50), 200.0)],
        target: 2000.0,
        target_time: NaiveTime::from_hms_opt(20, 0, 0).unwrap(),
    }
}

/// At 12:00 the day average is 350 / 12, and 1650 ml are left for 8 hours.
const NOON: Figures = Figures {
    total: 350.0,
    last_hour: 0.0,
    day_rate: 350.0 / 12.0,
    target_rate: 1650.0 / 8.0,
};

fn is_right(day: &Day, now: NaiveDateTime, figures: Figures) -> bool {
    day.compare(now, &figures).is_ok()
}

#[test]
fn each_figure_has_a_limit() {
    let (day, noon) = (day(), at(12, 0));
    assert!(is_right(&day, noon, NOON));
    // 0.2 ml for each drink, and 0.05 for the digits that `status` leaves out
    for (error, expected) in [(0.44, true), (-0.44, true), (0.46, false), (-0.46, false)] {
        let (total, last_hour) = (NOON.total + error, NOON.last_hour + error);
        assert_eq!(is_right(&day, noon, Figures { total, ..NOON }), expected);
        assert_eq!(
            is_right(&day, noon, Figures { last_hour, ..NOON }),
            expected
        );
    }
    // The average falls by 0.04 in the last minute, and the required rate rises by 0.44 in each
    for (error, expected) in [(0.48, true), (-0.44, true), (0.52, false), (-0.46, false)] {
        let day_rate = NOON.day_rate + error;
        assert_eq!(
            is_right(&day, noon, Figures { day_rate, ..NOON }),
            expected,
            "{error}"
        );
    }
    for (error, expected) in [(0.85, true), (-0.85, true), (0.95, false), (-0.95, false)] {
        let target_rate = NOON.target_rate + error;
        assert_eq!(
            is_right(
                &day,
                noon,
                Figures {
                    target_rate,
                    ..NOON
                }
            ),
            expected,
            "{error}"
        );
    }
}

#[test]
fn the_problem_says_what_was_expected() {
    let wrong = Figures {
        total: 340.0,
        ..NOON
    };
    let problem = day().compare(at(12, 0), &wrong).unwrap_err();
    assert_eq!(problem, "total is 340.0, not 350.0");
}

#[test]
fn the_greatest_difference_is_given() {
    let figures = Figures {
        total: 350.3,
        ..NOON
    };
    let difference = day().compare(at(12, 0), &figures).unwrap();
    assert!((difference - 0.3).abs() < 0.001, "{difference}");
}

#[test]
fn only_drinks_of_the_last_hour_count_for_it() {
    for (minute, last_hour) in [(9, 350.0), (11, 200.0)] {
        let now = at(11, minute);
        let hour = 11.0 + f64::from(minute) / 60.0;
        let figures = Figures {
            last_hour,
            day_rate: 350.0 / hour,
            target_rate: 1650.0 / (20.0 - hour),
            ..NOON
        };
        assert!(is_right(&day(), now, figures), "11:{minute}");
    }
}

#[test]
fn rates_use_at_least_an_hour() {
    let late = Figures {
        day_rate: 350.0 / 21.0,
        target_rate: 1650.0,
        ..NOON
    };
    assert!(is_right(&day(), at(21, 0), late));
    // The drinks of the day before do not count
    let mut day = day();
    day.drinks.push((at(0, 10) + TimeDelta::days(1), 100.0));
    let next_day = Figures {
        total: 100.0,
        last_hour: 100.0,
        day_rate: 100.0,
        target_rate: 1900.0 / (20.0 - 0.25),
    };
    assert!(is_right(&day, at(0, 15) + TimeDelta::days(1), next_day));
}

#[test]
fn nothing_is_left_to_drink_once_the_target_is_met() {
    let day = Day {
        target: 300.0,
        ..day()
    };
    let met = Figures {
        target_rate: 0.0,
        ..NOON
    };
    assert!(is_right(&day, at(12, 0), met));
}
