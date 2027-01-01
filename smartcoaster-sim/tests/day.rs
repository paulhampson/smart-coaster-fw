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

//! SIM-DAY: one day of drinks and refills, and the start of the next.

mod common;

use chrono::{NaiveDateTime, NaiveTime, TimeDelta};
use common::golden::Golden;
use common::{assert_near, calibrated_coaster, load, number, restart, wake};
use smartcoaster_sim::Coaster;
use smartcoaster_test_macros::req;

const DAILY_TARGET: f64 = 2000.0;
const TARGET_HOUR: f64 = 20.0;
const FULL: f64 = 600.0;
/// Each drink adds the error of two weighings, of at most this many grams
const ERROR: f64 = 0.2;

enum Event {
    Drink(f64),
    Refill,
}
use Event::{Drink, Refill};

/// In order. None is within a minute of a whole hour, because the figures are up to a minute old.
const EVENTS: [(&str, Event); 15] = [
    ("08:20", Drink(150.0)),
    ("09:10", Drink(200.0)),
    ("09:50", Drink(120.0)),
    ("10:30", Refill),
    ("10:40", Drink(180.0)),
    ("11:45", Drink(90.0)),
    ("12:15", Drink(250.0)),
    ("13:05", Refill),
    ("13:30", Drink(100.0)),
    ("15:10", Drink(75.0)),
    ("15:55", Drink(210.0)),
    ("17:20", Refill),
    ("17:40", Drink(300.0)),
    ("19:15", Drink(130.0)),
    ("21:30", Drink(60.0)),
];

fn now(coaster: &mut Coaster) -> NaiveDateTime {
    coaster.get("rtc get").parse().unwrap()
}

/// Lets time pass until this time on the clock.
fn wait_until(coaster: &mut Coaster, time: NaiveDateTime) {
    let wait = time - now(coaster);
    assert!(wait >= TimeDelta::zero(), "{time} has passed");
    coaster.advance(wait.num_seconds() as f64);
}

fn hours(time: NaiveDateTime) -> f64 {
    (time.time() - NaiveTime::MIN).num_seconds() as f64 / 3600.0
}

/// What has been drunk, as a person with pen and paper would keep it.
#[derive(Default)]
struct Diary(Vec<(NaiveDateTime, f64)>);

impl Diary {
    fn since(&self, time: NaiveDateTime) -> (f64, f64) {
        let drinks = self.0.iter().filter(|(at, _)| *at > time);
        let drinks: Vec<f64> = drinks.map(|(_, amount)| *amount).collect();
        (drinks.iter().sum(), drinks.len() as f64 * ERROR + 0.05)
    }

    /// Compares the figures and the log with the diary.
    #[track_caller]
    fn check(&self, coaster: &mut Coaster) {
        let now = now(coaster);
        let status = coaster.values("status");
        let figure = |name: &str| number(&status[name]);
        let (total, total_error) = self.since(now.date().into());
        assert_near(&format!("{now} total"), figure("total"), total, total_error);

        let hour_ago = now - TimeDelta::hours(1);
        let (last_hour, error) = self.since(hour_ago);
        let what = format!("{now} last hour");
        assert_near(&what, figure("last-hour"), last_hour, error);

        // The rates are up to a minute old
        let hour = hours(now);
        let rates = [hour - 1.1 / 60.0, hour].map(|hour| total / hour.max(1.0));
        let what = format!("{now} day rate");
        assert_near(
            &what,
            figure("day-rate"),
            rates[0],
            total_error + rates[0] - rates[1],
        );
        let left = (DAILY_TARGET - total).max(0.0);
        // The hours left are counted in whole minutes
        let rates =
            [hour + 1.0 / 60.0, hour - 1.1 / 60.0].map(|h| left / (TARGET_HOUR - h).max(1.0));
        let what = format!("{now} target rate");
        assert_near(
            &what,
            figure("target-rate"),
            rates[1],
            total_error + rates[0] - rates[1],
        );

        self.check_log(coaster, hour_ago);
    }

    /// There must be a record for every minute of the last hour, and for every drink in it.
    #[track_caller]
    fn check_log(&self, coaster: &mut Coaster, hour_ago: NaiveDateTime) {
        let records: Vec<(NaiveDateTime, f64)> = coaster
            .send("log dump 80")
            .iter()
            .map(|line| {
                let values: Vec<_> = line.split(' ').collect();
                let value = |i: usize| values[i].split_once('=').unwrap().1;
                (value(0).parse().unwrap(), number(value(1)))
            })
            .filter(|(time, _)| *time > hour_ago)
            .collect();
        for pair in records.windows(2) {
            let gap = pair[1].0 - pair[0].0;
            // A minute, and the time that it takes to weigh and to read the log
            assert!(
                gap.num_seconds() <= 62,
                "no record for {gap} from {}",
                pair[0].0
            );
        }
        assert!((records[0].0 - hour_ago).num_seconds() <= 62);
        let logged: Vec<_> = records.iter().filter(|(_, drink)| *drink > 0.0).collect();
        let drunk: Vec<_> = self.0.iter().filter(|(time, _)| *time > hour_ago).collect();
        assert_eq!(logged.len(), drunk.len(), "drinks in the log at {hour_ago}");
        for (logged, drunk) in logged.iter().zip(drunk) {
            assert_near("a drink in the log", logged.1, drunk.1, ERROR);
            assert!((logged.0 - drunk.0).num_seconds().abs() <= 5);
        }
    }
}

#[test]
#[req("MON-04", "MON-05", "NVM-03")]
fn a_day_of_drinks_is_counted() {
    let mut coaster = calibrated_coaster("day");
    coaster.send(&format!("setting set target-daily {DAILY_TARGET}"));
    coaster.send("setting set target-time 20:00:00");
    let today = now(&mut coaster).date();
    let mut screens = Golden::new("day");
    let mut diary = Diary::default();
    let mut vessel = FULL;
    load(&mut coaster, vessel);

    let mut events = EVENTS.iter().peekable();
    for hour in 9..=23 {
        let whole_hour = today.and_hms_opt(hour, 0, 0).unwrap();
        while let Some((time, event)) = events.peek() {
            let time = today.and_time(NaiveTime::parse_from_str(time, "%H:%M").unwrap());
            if time > whole_hour {
                break;
            }
            wait_until(&mut coaster, time);
            load(&mut coaster, 0.0);
            assert_eq!(coaster.value("status", "substate"), "VesselRemoved");
            if let Drink(amount) = event {
                vessel -= amount;
                diary.0.push((now(&mut coaster), *amount));
            } else {
                vessel = FULL;
            }
            load(&mut coaster, vessel);
            assert_eq!(coaster.value("status", "substate"), "VesselPlaced");
            events.next();
        }
        wait_until(&mut coaster, whole_hour - TimeDelta::seconds(5));
        wake(&mut coaster);
        wait_until(&mut coaster, whole_hour);
        // A different layout each hour, so that all of them are seen
        coaster.turn(1);
        coaster.advance(1.0);
        diary.check(&mut coaster);
        screens.add_pixels(format!("{hour:02}-00"), coaster.screen());
    }
    assert!(events.next().is_none());

    // The figures are up to a minute old, so the new day shows by now
    let tomorrow = today.succ_opt().unwrap();
    wait_until(&mut coaster, tomorrow.and_hms_opt(0, 1, 10).unwrap());
    diary.check(&mut coaster);
    // Nothing has moved since 23:00, so the display is blank. The next layout shows the total and target
    wake(&mut coaster);
    coaster.turn(1);
    coaster.advance(1.0);
    screens.add_pixels("midnight", coaster.screen());
    coaster.turn(-1);

    wait_until(&mut coaster, tomorrow.and_hms_opt(0, 5, 0).unwrap());
    load(&mut coaster, 0.0);
    diary.0.push((now(&mut coaster), 70.0));
    load(&mut coaster, vessel - 70.0);
    diary.check(&mut coaster);
    screens.add_pixels("next-day", coaster.screen());
    screens.check();
}

#[test]
#[req("MON-08")]
fn the_total_of_a_long_day_survives_a_restart() {
    let mut coaster = calibrated_coaster("long-day");
    coaster.send(&format!("setting set target-daily {DAILY_TARGET}"));
    coaster.send("setting set target-time 20:00:00");
    let today = now(&mut coaster).date();
    let mut diary = Diary::default();
    load(&mut coaster, FULL);
    // By the evening, the log has no room left for the first two
    for (hour, amount) in [(8, 500.0), (9, 400.0), (14, 500.0), (19, 500.0)] {
        wait_until(&mut coaster, today.and_hms_opt(hour, 30, 0).unwrap());
        load(&mut coaster, 0.0);
        diary.0.push((now(&mut coaster), amount));
        load(&mut coaster, FULL - amount);
        load(&mut coaster, 0.0);
        load(&mut coaster, FULL);
    }
    wait_until(&mut coaster, today.and_hms_opt(21, 0, 0).unwrap());
    diary.check(&mut coaster);

    restart(&mut coaster);
    // Placing the vessel shows the monitoring screen
    load(&mut coaster, FULL);
    diary.check(&mut coaster);
    let mut screens = Golden::new("long-day");
    // A layout that shows the total and its target
    coaster.turn(1);
    coaster.advance(1.0);
    screens.add_pixels("after-restart", coaster.screen());
    screens.check();
}
