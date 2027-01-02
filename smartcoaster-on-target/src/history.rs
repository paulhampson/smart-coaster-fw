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

//! What the coaster works out from its clock and its history, and the history itself.

use crate::clock::{clock, with_own_clock};
use crate::coaster::Coaster;
use crate::figures::{Day, Figures};
use crate::menu::open_menu;
use crate::records::{Record, Written, check};
use crate::reference::{Reference, reference};
use crate::suite::wait_until_started;
use crate::weighing::{EMPTY, put_on, use_calibration};
use chrono::{NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use smartcoaster_core::storage::layout;
use std::time::Duration;

/// A time on the day of these tests. It is far from any real date, so no other record can count towards it.
fn at(hour: u32, minute: u32) -> NaiveDateTime {
    let day = NaiveDate::from_ymd_opt(2030, 6, 10).expect("it is a date");
    day.and_time(NaiveTime::MIN) + TimeDelta::minutes((hour * 60 + minute).into())
}

fn set_clock(coaster: &mut Coaster, time: NaiveDateTime) -> Result<(), String> {
    coaster.send(&format!("rtc set {time:?}"))?;
    Ok(())
}

/// Runs a test that begins at this time, with an empty history, a calibration and nothing on the scale. Afterwards, also
/// if it failed, puts the clock right and clears the history. If the test was stopped, no more commands can be sent.
fn from_time(
    coaster: &mut Coaster,
    time: NaiveDateTime,
    test: fn(&mut Coaster) -> Result<(), String>,
) -> Result<(), String> {
    wait_until_started(coaster)?;
    let result = with_own_clock(coaster, |coaster| {
        start_empty(coaster, time)?;
        test(coaster)
    });
    let cleared = coaster.send("log clear");
    result.and(cleared.map(|_| ()))
}

fn start_empty(coaster: &mut Coaster, time: NaiveDateTime) -> Result<(), String> {
    set_clock(coaster, time)?;
    coaster.send("log clear")?;
    // This restarts it, so the total of before is gone too
    use_calibration(coaster, EMPTY, 5)?;
    coaster.send("weight set 0")?;
    coaster.pause(Duration::from_secs(5))
}

fn restart(coaster: &mut Coaster) -> Result<(), String> {
    coaster.restart()?;
    wait_until_started(coaster)?;
    // The total comes from the history
    coaster.pause(Duration::from_secs(5))
}

fn set(coaster: &mut Coaster, setting: &str, value: impl std::fmt::Display) -> Result<(), String> {
    coaster.send(&format!("setting set {setting} {value}"))?;
    Ok(())
}

fn number(coaster: &mut Coaster, name: &str) -> Result<f64, String> {
    let value = coaster.value("status", name)?;
    value.parse().map_err(|_| format!("{name} is {value}"))
}

/// Someone who drinks from one vessel, and keeps count.
struct Drinker {
    /// What is in the vessel, in ml
    vessel: f64,
    day: Day,
    checks: usize,
    greatest: f64,
}

impl Drinker {
    /// Places a vessel with this much in it.
    fn new(coaster: &mut Coaster, vessel: f64, target: f64, hour: u32) -> Result<Self, String> {
        put_on(coaster, vessel)?;
        Ok(Self {
            vessel,
            day: Day {
                drinks: Vec::new(),
                target,
                target_time: at(hour, 0).time(),
            },
            checks: 0,
            greatest: 0.0,
        })
    }

    fn drink(&mut self, coaster: &mut Coaster, ml: f64) -> Result<(), String> {
        put_on(coaster, 0.0)?;
        self.vessel -= ml;
        self.day.drinks.push((clock(coaster)?, ml));
        put_on(coaster, self.vessel)
    }

    /// Compares what the coaster gives with what is right.
    fn check(&mut self, coaster: &mut Coaster, when: &str) -> Result<(), String> {
        let now = clock(coaster)?;
        let figures = Figures {
            total: number(coaster, "total")?,
            last_hour: number(coaster, "last-hour")?,
            day_rate: number(coaster, "day-rate")?,
            target_rate: number(coaster, "target-rate")?,
        };
        let difference = self.day.compare(now, &figures);
        let difference = difference.map_err(|problem| format!("{when}: {problem}"))?;
        self.checks += 1;
        self.greatest = self.greatest.max(difference);
        Ok(())
    }
}

/// HT-05
pub fn rates(coaster: &mut Coaster) -> Result<(), String> {
    from_time(coaster, at(10, 0), |coaster| {
        set(coaster, "target-type", 0)?;
        set(coaster, "target-daily", 2000)?;
        set(coaster, "target-time", "20:00:00")?;
        let mut drinker = Drinker::new(coaster, 600.0, 2000.0, 20)?;
        for (time, ml) in [(at(10, 10), 150.0), (at(10, 50), 200.0)] {
            set_clock(coaster, time)?;
            drinker.drink(coaster, ml)?;
            drinker.check(coaster, &format!("after {ml} ml"))?;
        }
        set_clock(coaster, at(11, 30))?;
        // The last-hour figure is worked out again within a minute
        coaster.pause(Duration::from_secs(62))?;
        drinker.check(coaster, "40 minutes after the last drink")?;
        restart(coaster)?;
        drinker.check(coaster, "after a restart")?;

        // The new values must count without a restart
        let a_moment = Duration::from_secs(1);
        set(coaster, "target-type", 1)?;
        for target in [250, 300] {
            set(coaster, "target-hourly", target)?;
            coaster.pause(a_moment)?;
            let mode = coaster.value("status", "mode")?;
            let rate = number(coaster, "target-rate")?;
            if mode != "hourly" || rate != f64::from(target) {
                return Err(format!(
                    "the target is {rate} and {mode}, not {target} and hourly"
                ));
            }
        }
        set(coaster, "target-type", 0)?;
        for (target, hour, when) in [
            (3000, 18, "with a new daily target"),
            (3000, 11, "after the target time"),
            (300, 18, "with the target reached"),
        ] {
            set(coaster, "target-daily", target)?;
            set(coaster, "target-time", format!("{hour}:00:00"))?;
            drinker.day.target = target.into();
            drinker.day.target_time = at(hour, 0).time();
            coaster.pause(a_moment)?;
            drinker.check(coaster, when)?;
        }
        let (count, greatest) = (4 * drinker.checks, drinker.greatest);
        coaster.note(format!(
            "{count} figures compared, at most {greatest:.1} from what the test worked out"
        ));
        Ok(())
    })
}

/// The second layout, with a total, an average and a target of 0.
const NOTHING_DRUNK: Reference =
    reference!("monitoring", "layout-2-zero", Reference::BELOW_STATUS_BAR);

/// HT-06
pub fn midnight(coaster: &mut Coaster) -> Result<(), String> {
    from_time(coaster, at(22, 0), |coaster| {
        set(coaster, "target-daily", 0)?;
        set(coaster, "target-time", "21:00:00")?;
        set(coaster, "layout", 1)?;
        // The display shows the layout that was stored when it started
        restart(coaster)?;
        coaster.send("weight set 0")?;
        coaster.pause(Duration::from_secs(5))?;
        let mut drinker = Drinker::new(coaster, 400.0, 0.0, 21)?;
        drinker.drink(coaster, 150.0)?;
        drinker.check(coaster, "in the evening")?;

        set_clock(coaster, at(23, 59) + TimeDelta::seconds(50))?;
        let left = at(24, 0) - clock(coaster)?;
        let left = left.to_std().map_err(|_| "midnight has passed already")?;
        let midnight = coaster.time() + left;
        coaster.pause_until(midnight - Duration::from_secs(2))?;
        let total = number(coaster, "total")?;
        if (total - 150.0).abs() > 0.5 {
            return Err(format!("the total is {total} just before midnight"));
        }
        coaster.save_screen("before-midnight")?;
        // The clock gives whole seconds, and the drawing takes a moment
        coaster.wait_for_screen(&NOTHING_DRUNK, midnight + Duration::from_secs(60 + 2))?;
        let Some(after) = coaster.time().checked_sub(midnight) else {
            return Err("the screen showed a new day before midnight".into());
        };
        let after = after.as_secs_f64();
        coaster.note(format!("the screen shows 0 ml {after:.1} s after midnight"));

        drinker.check(coaster, "after midnight")?;
        drinker.drink(coaster, 100.0)?;
        drinker.check(coaster, "after the first drink of the day")?;
        restart(coaster)?;
        drinker.check(coaster, "after a restart")
    })
}

/// A record and what `sequential_storage` adds to it, in bytes.
const RECORD_SIZE: usize = 48;
/// More than the log can hold.
const RECORDS: usize =
    (layout::CONSUMPTION_LOG.end - layout::CONSUMPTION_LOG.start) as usize / RECORD_SIZE + 300;
/// How many are written at a time. It takes a second or two.
const PART: usize = 100;

fn records(coaster: &mut Coaster) -> Result<Vec<Record>, String> {
    // So many that the coaster does not count them first
    let lines = coaster.send("log dump 100000")?;
    lines.iter().map(|line| Record::parse(line)).collect()
}

const CLEAR: Reference = reference!("menu", "drink-clear-logged-data");
const KEEP: Reference = reference!("settings", "clear-data-no");

/// HT-12
pub fn history(coaster: &mut Coaster) -> Result<(), String> {
    from_time(coaster, at(12, 0), |coaster| {
        let drunk = 100.0;
        let mut drinker = Drinker::new(coaster, 400.0, 0.0, 21)?;

        let parts = RECORDS.div_ceil(PART);
        let last = at(11, 59);
        let before = |records: usize| last - TimeDelta::minutes(records as i64);
        let clock_begun = clock(coaster)?;
        let begun = coaster.time();
        for part in (0..parts).rev() {
            let time = before(part * PART);
            coaster.send(&format!("log fill {PART} {time:?}"))?;
        }
        let seconds = (coaster.time() - begun).as_secs_f64();
        drinker.drink(coaster, drunk)?;
        let written = |now| Written {
            first: before(parts * PART - 1),
            last,
            begun: clock_begun,
            drink: drunk,
            now,
        };
        let now = clock(coaster)?;
        let kept = check(&records(coaster)?, &written(now))?;
        let (all, days) = (parts * PART, kept as f64 / (24.0 * 60.0));
        coaster.note(format!(
            "{all} records written in {seconds:.0} s. The newest {kept} are left, {days:.1} days, with none missing"
        ));

        open_menu(coaster)?;
        coaster.send("btn click")?;
        // Its first item shows a setting. The next step checks that the menu is open
        coaster.pause(Duration::from_millis(500))?;
        coaster.step("enc 3", &CLEAR)?;
        coaster.step("btn click", &KEEP)?;
        coaster.step("btn click", &CLEAR)?;
        // Time for a clear to begin, if there is one
        coaster.pause(Duration::from_secs(1))?;
        let now = clock(coaster)?;
        check(&records(coaster)?, &written(now)).map_err(|e| format!("after No: {e}"))?;

        coaster.step("btn click", &KEEP)?;
        coaster.step("enc -1", &reference!("settings", "clear-data-yes"))?;
        let cleared = clock(coaster)?;
        let begun = coaster.time();
        coaster.step("btn click", &CLEAR)?;
        wait_for_storage(coaster, begun + Duration::from_secs(60))?;
        let seconds = (coaster.time() - begun).as_secs_f64();
        let left = records(coaster)?;
        if let Some(old) = left.iter().find(|record| record.time < cleared) {
            return Err(format!("after Yes: the record of {:?} is there", old.time));
        }
        for name in ["total", "last-hour"] {
            let value = number(coaster, name)?;
            if value != 0.0 {
                return Err(format!("after Yes: {name} is {value}"));
            }
        }
        coaster.note(format!("clearing them took {seconds:.0} s"));
        Ok(())
    })
}

/// Waits until the storage task has cleared the history. It stores a setting only after that. To read the history
/// meanwhile would hold up the clearing, and could find it half cleared.
fn wait_for_storage(coaster: &mut Coaster, end: Duration) -> Result<(), String> {
    coaster.pause(Duration::from_secs(1))?;
    // No other task uses the brightness in a way that matters here
    while let Err(problem) = set(coaster, "led-brightness", 100) {
        if coaster.time() > end {
            return Err(format!("the history was not cleared in time: {problem}"));
        }
        coaster.pause(Duration::from_secs(1))?;
    }
    Ok(())
}
