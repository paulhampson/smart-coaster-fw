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

//! The test of the monitoring layouts.

use crate::clock::{TIME_IN_IMAGES, set_clock, with_own_clock};
use crate::coaster::Coaster;
use crate::reference::{Reference, reference};
use crate::suite::wait_until_started;
use crate::weighing::{put_on, use_exact_calibration};
use std::time::Duration;

/// The images of the five layouts with these figures.
macro_rules! layouts {
    ($figures:literal, $rows:expr) => {
        [
            reference!("monitoring", concat!("layout-1-", $figures), $rows),
            reference!("monitoring", concat!("layout-2-", $figures), $rows),
            reference!("monitoring", concat!("layout-3-", $figures), $rows),
            reference!("monitoring", concat!("layout-4-", $figures), $rows),
            reference!("monitoring", concat!("layout-5-", $figures), $rows),
        ]
    };
}

const ZERO: [Reference; 5] = layouts!("zero", Reference::WHOLE);
const TYPICAL: [Reference; 5] = layouts!("typical", Reference::BELOW_STATUS_BAR);
const VESSEL_REMOVED: [Reference; 5] = layouts!("vessel-removed", Reference::BELOW_STATUS_BAR);
const HOURLY: [Reference; 5] = layouts!("hourly", Reference::BELOW_STATUS_BAR);

/// At this time, the average is 142 ml/hour and 271 whole minutes are left until 10:30, which gives a target rate of
/// 255 ml/hour. That is so for 55 s. The clock in the images does not go with their figures.
const TIME_OF_FIGURES: &str = "2026-03-15T05:58:05";
const TOTAL: f64 = 850.0;
/// Shown as 120. Layouts 4 and 5 show what is missing to the target rate without its fraction, so 120 would give 1 less.
const LAST_HOUR: f64 = 119.5625;

/// Turns through the layouts, from the first one to the first.
fn turn_through(coaster: &mut Coaster, layouts: &[Reference; 5]) -> Result<(), String> {
    let end = coaster.time() + Duration::from_secs(5);
    coaster.wait_for_screen(&layouts[0], end)?;
    for layout in layouts[1..].iter().chain(&layouts[..1]) {
        coaster.step("enc 1", layout)?;
    }
    Ok(())
}

/// HT-07
pub fn monitoring_layouts(coaster: &mut Coaster) -> Result<(), String> {
    wait_until_started(coaster)?;
    with_own_clock(coaster, |coaster| {
        // Before the restart, so that drinks of other tests are not in the last hour
        set_clock(coaster, TIME_IN_IMAGES)?;
        use_exact_calibration(coaster)?;
        set_clock(coaster, TIME_IN_IMAGES)?;
        put_on(coaster, 300.0)?;
        turn_through(coaster, &ZERO)?;

        put_on(coaster, 0.0)?;
        drink_to_the_figures(coaster)?;
        // The last hour is then worked out from the history
        restart_at_the_figures(coaster)?;
        turn_through(coaster, &TYPICAL)?;
        put_on(coaster, 0.0)?;
        turn_through(coaster, &VESSEL_REMOVED)?;

        coaster.send("setting set target-hourly 255")?;
        coaster.send("setting set target-type 1")?;
        set_clock(coaster, TIME_OF_FIGURES)?;
        put_on(coaster, 300.0)?;
        turn_through(coaster, &HOURLY)?;

        coaster.step("enc 2", &HOURLY[2])?;
        coaster.send("setting set target-type 0")?;
        // The layout is saved a moment later
        coaster.pause(Duration::from_secs(2))?;
        restart_at_the_figures(coaster)?;
        let end = coaster.time() + Duration::from_secs(5);
        coaster.wait_for_screen(&TYPICAL[2], end)?;
        coaster.note_matches();
        Ok(())
    })
}

fn drink_to_the_figures(coaster: &mut Coaster) -> Result<(), String> {
    const FULL: f64 = 900.0;
    coaster.send("setting set target-daily 2000")?;
    coaster.send("setting set target-time 10:30:00")?;
    set_clock(coaster, "2026-03-15T03:00:00")?;
    for grams in [FULL, 0.0, FULL - (TOTAL - LAST_HOUR), 0.0] {
        put_on(coaster, grams)?;
    }
    set_clock(coaster, TIME_OF_FIGURES)?;
    for grams in [FULL, 0.0, FULL - LAST_HOUR, 0.0] {
        put_on(coaster, grams)?;
    }
    Ok(())
}

/// Restarts the coaster, and puts a vessel on it while the figures are right.
fn restart_at_the_figures(coaster: &mut Coaster) -> Result<(), String> {
    set_clock(coaster, TIME_OF_FIGURES)?;
    coaster.restart()?;
    wait_until_started(coaster)?;
    put_on(coaster, 0.0)?;
    set_clock(coaster, TIME_OF_FIGURES)?;
    put_on(coaster, 300.0)
}
