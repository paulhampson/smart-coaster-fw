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

//! The test of the date and time, and what other tests do with the clock.

use crate::coaster::Coaster;
use crate::menu::{EntryScreen, entry_screen, open_system_menu};
use crate::suite::wait_until_started;
use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::time::Duration;

/// The date and time in the reference images, without the seconds. An image matches for the rest of this minute.
pub const TIME_IN_IMAGES: &str = "2026-03-14T14:25:05";

/// What the clock gives. In the first second after a start, this waits until the coaster has read it.
pub fn clock(coaster: &mut Coaster) -> Result<NaiveDateTime, String> {
    let end = coaster.time() + Duration::from_secs(3);
    while coaster.time() < end {
        let now = coaster.send("rtc get")?.join(" ");
        let now: NaiveDateTime = now.parse().map_err(|_| format!("the clock gives {now}"))?;
        if now.date() != NaiveDate::default() {
            return Ok(now);
        }
        coaster.pause(Duration::from_millis(100))?;
    }
    Err("the coaster does not know the time".into())
}

pub fn set_clock(coaster: &mut Coaster, time: &str) -> Result<(), String> {
    coaster.send(&format!("rtc set {time}")).map(|_| ())
}

/// The time by the coaster's clock, less the time by the computer's. It is the same later if the clock keeps time.
fn clock_offset(coaster: &mut Coaster) -> Result<TimeDelta, String> {
    let time = coaster.time();
    Ok(clock(coaster)? - NaiveDateTime::default() - delta(time))
}

fn delta(time: Duration) -> TimeDelta {
    TimeDelta::milliseconds(time.as_millis() as i64)
}

/// Runs a test that sets the clock, and then puts the clock right again, also if the test panics. It starts before the
/// clock is first read.
pub fn with_own_clock(
    coaster: &mut Coaster,
    test: impl FnOnce(&mut Coaster) -> Result<(), String>,
) -> Result<(), String> {
    /// On average, the time is half a second old when it is read, and is stored half a second after it is sent. The
    /// rest rounds it
    const DELAY: TimeDelta = TimeDelta::milliseconds(1500);
    // This can wait for the coaster to read its clock. The offset is right only without such a wait
    clock(coaster)?;
    let offset = clock_offset(coaster)?;
    let result = catch_unwind(AssertUnwindSafe(|| test(coaster)));
    let now = NaiveDateTime::default() + offset + delta(coaster.time()) + DELAY;
    let put_right = set_clock(coaster, &now.format("%Y-%m-%dT%H:%M:%S").to_string());
    // The runner reports the panic
    let result = result.unwrap_or_else(|panic| resume_unwind(panic));
    result.and(put_right)
}

const DATE_TIME: EntryScreen = entry_screen!(
    "date-time",
    ["day", "month", "year", "hour", "minute"],
    "device-set-date-time"
);

/// HT-11
pub fn date_and_time(coaster: &mut Coaster) -> Result<(), String> {
    wait_until_started(coaster)?;
    with_own_clock(coaster, |coaster| {
        set_clock(coaster, TIME_IN_IMAGES)?;
        let before = clock_offset(coaster)?;
        open_system_menu(coaster)?;
        coaster.step("enc 3", DATE_TIME.item)?;
        DATE_TIME.look_and_cancel(coaster)?;
        // Longer than it takes to set the clock
        coaster.pause(Duration::from_secs(3))?;
        expect_same(before, clock_offset(coaster)?, "after Cancel")?;

        set_clock(coaster, TIME_IN_IMAGES)?;
        // From 14 March 2026, 14:25
        DATE_TIME.enter(coaster, &[-2, 8, 1, 7, 19])?;
        coaster.pause(Duration::from_secs(3))?;
        let now = clock(coaster)?;
        // The seconds go on from those at which the screen was opened
        let wanted = "2027-11-12T21:44:00".parse::<NaiveDateTime>();
        let wanted = wanted.expect("this is a time");
        if !(0..75).contains(&(now - wanted).num_seconds()) {
            return Err(format!(
                "the clock gives {now}, not {wanted} or a little later"
            ));
        }

        let before = clock_offset(coaster)?;
        coaster.restart()?;
        wait_until_started(coaster)?;
        coaster.pause(Duration::from_secs(5))?;
        let error = expect_same(before, clock_offset(coaster)?, "after a restart")?;
        coaster.note_matches();
        coaster.note(format!(
            "after a restart, the clock is {error:.1} s from the time that it should have"
        ));
        Ok(())
    })
}

/// Gives how far the clock is from the time that it should have, in seconds.
fn expect_same(before: TimeDelta, after: TimeDelta, when: &str) -> Result<f64, String> {
    let error = (after - before).num_milliseconds().abs() as f64 / 1000.0;
    if error > 2.0 {
        return Err(format!(
            "{when}, the clock is {error:.1} s from the time that it should have"
        ));
    }
    Ok(error)
}
