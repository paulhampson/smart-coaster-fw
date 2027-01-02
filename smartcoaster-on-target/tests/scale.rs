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

//! The limits of HT-02, on made-up readings.

use smartcoaster_on_target::scale::{Reading, check};
use smartcoaster_test_macros::req;

const EMPTY: i32 = -384_875;
/// 2.5 g
const NOISE: i32 = 524;
/// 10 g
const FAR: i32 = 2098;

/// A minute of readings that are all right.
fn good() -> Vec<Reading> {
    let reading = |i: u32| Reading {
        number: 50 + i,
        ms: 12_000 + 250 * i,
        counts: Some(EMPTY + [0, 100, -100][i as usize % 3]),
        high_us: 11,
    };
    (0..241).map(reading).collect()
}

fn problems(change: impl FnOnce(&mut Vec<Reading>)) -> Vec<String> {
    let mut readings = good();
    change(&mut readings);
    check("at rest", &readings).0
}

#[test]
#[req("WGH-01")]
fn good_readings_pass_and_are_described() {
    let (problems, note) = check("at rest", &good());
    assert_eq!(problems, [""; 0]);
    assert_eq!(
        note,
        "at rest: 4.00 readings per second, at most 0.5 g from the middle, 0 false of 241, \
         clock line high for at most 11 us"
    );
}

#[test]
#[req("WGH-01")]
fn readings_that_come_too_slowly_or_are_missing_fail() {
    let late = |ms| move |r: &mut Vec<Reading>| r[240].ms += ms;
    assert_eq!(problems(late(100)), [""; 0]);
    assert_eq!(
        problems(late(101)),
        ["at rest: 240 readings took 60.101 s, which is fewer than 4 per second"]
    );
    let missing = problems(|r| {
        r.remove(100);
    });
    assert!(
        missing.contains(&"at rest: no reading between 149 and 151".to_string()),
        "{missing:?}"
    );
    assert_eq!(check("at rest", &[]).0, ["at rest: no readings"]);
}

#[test]
fn a_driver_error_fails() {
    let error = problems(|r| r[7].counts = None);
    assert_eq!(error, ["at rest: reading 57 failed"]);
    let all = problems(|r| r.iter_mut().for_each(|r| r.counts = None));
    assert_eq!(all.len(), 241);
}

#[test]
fn noise_has_a_limit() {
    for sign in [1, -1] {
        let noise =
            |counts: i32| move |r: &mut Vec<Reading>| r[9].counts = Some(EMPTY + sign * counts);
        assert_eq!(problems(noise(NOISE)), [""; 0]);
        assert_eq!(
            problems(noise(NOISE + 126)),
            ["at rest: reading 59 is 3.1 g from the middle, more than 2.5 g"]
        );
        assert_eq!(problems(noise(FAR)).len(), 1, "not yet a false reading");
        assert_eq!(
            problems(noise(FAR + 2)),
            ["at rest: 1 of 241 readings are false"]
        );
    }
}

#[test]
fn no_reading_may_be_false() {
    let falses = |count: usize| {
        move |r: &mut Vec<Reading>| {
            r[20..20 + count]
                .iter_mut()
                .for_each(|r| r.counts = Some(-1));
        }
    };
    assert_eq!(
        problems(falses(1)),
        ["at rest: 1 of 241 readings are false"]
    );
    assert_eq!(
        problems(falses(3)),
        ["at rest: 3 of 241 readings are false"]
    );
}

#[test]
fn a_long_clock_pulse_fails() {
    assert_eq!(problems(|r| r[3].high_us = 60), [""; 0]);
    assert_eq!(
        problems(|r| r[3].high_us = 61),
        ["at rest: the clock line was high for 61 us in reading 53, more than 60 us"]
    );
}

#[test]
fn readings_are_understood() {
    let line = "number=412 ms=103250 counts=-384875 high-us=11";
    let reading = Reading {
        number: 412,
        ms: 103_250,
        counts: Some(-384_875),
        high_us: 11,
    };
    assert_eq!(Reading::parse(line), Ok(reading));
    let failed = Reading::parse("number=1 ms=2 counts=error high-us=0").unwrap();
    assert_eq!(failed.counts, None);
    for damaged in [
        "",
        "number=1 ms=2 counts=3",
        "number=1 ms=2 counts=x high-us=0",
    ] {
        assert!(Reading::parse(damaged).is_err(), "{damaged:?}");
    }
}
