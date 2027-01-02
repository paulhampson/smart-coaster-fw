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

//! The test of the settings.

use crate::clock::{clock, set_clock, with_own_clock};
use crate::coaster::Coaster;
use crate::menu::{EntryScreen, entry_screen, menu, open_menu};
use crate::reference::{Reference, reference};
use crate::suite::{WAITING, wait_until_started};
use crate::weighing::{expect_substate, put_on, use_exact_calibration};
use std::ops::Range;
use std::time::Duration;

const DAILY_TARGET: EntryScreen = entry_screen!(
    "daily-target",
    ["digit-1", "digit-2", "digit-3", "digit-4", "digit-5"],
    "drink-target"
);
const HOURLY_TARGET: EntryScreen = EntryScreen {
    item: &reference!("menu", "drink-target", BELOW_TARGET_TYPE),
    ..entry_screen!(
        "hourly-target",
        ["digit-1", "digit-2", "digit-3", "digit-4"],
        "drink-target"
    )
};
/// The images of the items below the target type have the daily one. The rest of them is the same with the hourly one.
const BELOW_TARGET_TYPE: Range<usize> = 23..Reference::WHOLE.end;
const TARGET_TIME: EntryScreen =
    entry_screen!("target-time", ["hour", "minute"], "drink-daily-target-time");
const EMPTY_LIMIT: EntryScreen = entry_screen!(
    "empty-limit",
    ["digit-1", "digit-2", "digit-3"],
    "device-empty-limit"
);

/// The images with the display brightness highlighted, down to that item
const ABOVE_TIMEOUT: Range<usize> = 0..33;

/// The values that the images of the entry screens have. The empty limit has its default there.
const VALUES_IN_IMAGES: [&str; 3] = [
    "target-daily 2000",
    "target-hourly 250",
    "target-time 21:00:00",
];

/// What the test enters or chooses.
const CHOSEN: [(&str, &str); 8] = [
    ("target-type", "1"),
    ("target-daily", "3500"),
    ("target-hourly", "240"),
    ("target-time", "20:30:00"),
    ("led-brightness", "200"),
    ("display-brightness", "255"),
    ("display-timeout", "5"),
    ("empty-limit", "45"),
];

/// HT-10
pub fn every_setting(coaster: &mut Coaster) -> Result<(), String> {
    wait_until_started(coaster)?;
    with_own_clock(coaster, |coaster| {
        for value in VALUES_IN_IMAGES {
            coaster.send(&format!("setting set {value}"))?;
        }
        // A day without drinks
        set_clock(coaster, "2026-03-20T08:00:00")?;
        use_exact_calibration(coaster)?;

        open_menu(coaster)?;
        set_targets(coaster)?;
        let peak = set_device(coaster)?;
        check_stored(coaster, "before the restart")?;
        // A setting is stored a moment after it is chosen
        coaster.pause(Duration::from_secs(2))?;

        coaster.restart()?;
        wait_until_started(coaster)?;
        check_stored(coaster, "after the restart")?;
        put_on(coaster, 0.0)?;
        check_after_restart(coaster, peak)?;
        check_timeout(coaster)?;
        check_empty_limit(coaster)?;
        coaster.note_matches();
        Ok(())
    })
}

fn check_stored(coaster: &mut Coaster, when: &str) -> Result<(), String> {
    for (name, wanted) in CHOSEN {
        expect_stored(coaster, name, wanted, when)?;
    }
    Ok(())
}

fn expect_stored(
    coaster: &mut Coaster,
    name: &str,
    wanted: &str,
    when: &str,
) -> Result<(), String> {
    let stored = coaster.send(&format!("setting get {name}"))?.join(" ");
    if stored != wanted {
        return Err(format!("{when}: {name} is {stored}, not {wanted}"));
    }
    Ok(())
}

/// Waits until `status` has this value.
fn expect_status(coaster: &mut Coaster, name: &str, wanted: &str) -> Result<(), String> {
    let end = coaster.time() + Duration::from_secs(2);
    loop {
        let value = coaster.value("status", name)?;
        if value == wanted {
            return Ok(());
        }
        if coaster.time() > end {
            return Err(format!("the {name} in use is {value}, not {wanted}"));
        }
        coaster.pause(Duration::from_millis(50))?;
    }
}

/// From the first item of the menu, and back to it.
fn set_targets(coaster: &mut Coaster) -> Result<(), String> {
    let [daily, hourly] = menu!["drink-target-type-daily", "drink-target-type-hourly"];
    coaster.step("btn click", &daily)?;
    coaster.step("enc 1", DAILY_TARGET.item)?;
    DAILY_TARGET.look_and_cancel(coaster)?;
    expect_stored(coaster, "target-daily", "2000", "after Cancel")?;
    DAILY_TARGET.enter(coaster, &[0, 1, 5, 0, 0])?;
    expect_status(coaster, "target", "3500.0")?;

    coaster.step("enc 1", TARGET_TIME.item)?;
    TARGET_TIME.look_and_cancel(coaster)?;
    expect_stored(coaster, "target-time", "21:00:00", "after Cancel")?;
    TARGET_TIME.enter(coaster, &[-1, 30])?;
    expect_status(coaster, "mode", "daily")?;
    expect_rate_until_target_time(coaster)?;

    coaster.step("enc -2", &daily)?;
    coaster.step("btn click", &hourly)?;
    expect_status(coaster, "mode", "hourly")?;
    coaster.step("enc 1", HOURLY_TARGET.item)?;
    HOURLY_TARGET.look_and_cancel(coaster)?;
    expect_stored(coaster, "target-hourly", "250", "after Cancel")?;
    HOURLY_TARGET.enter(coaster, &[0, 0, -1, 0])?;
    expect_status(coaster, "target-rate", "240.0")?;
    // The other target has to stay as it is
    expect_stored(coaster, "target-daily", "3500", "after the hourly target")?;

    let back = reference!("menu", "drink-back", BELOW_TARGET_TYPE);
    let [first] = menu!["settings-drink-monitoring"];
    coaster.step("enc 3", &back)?;
    coaster.step("btn click", &first)
}

/// Nothing has been drunk, so 3500 ml are left until 20:30.
fn expect_rate_until_target_time(coaster: &mut Coaster) -> Result<(), String> {
    // The coaster works it out when the setting changes
    coaster.pause(Duration::from_millis(500))?;
    let rate = coaster.value("status", "target-rate")?;
    let rate: f64 = rate.parse().map_err(|_| format!("the rate is {rate}"))?;
    let now = clock(coaster)?;
    let target_time = now.date().and_hms_opt(20, 30, 0).expect("it is a time");
    let wanted = 3500.0 / ((target_time - now).num_seconds() as f64 / 3600.0);
    // The coaster uses whole minutes
    if (rate - wanted).abs() > 1.0 {
        return Err(format!("the target rate is {rate}, not {wanted:.1}"));
    }
    Ok(())
}

/// From the first item of the menu, and out of the menu. Gives the brightest light of the LEDs at the end.
fn set_device(coaster: &mut Coaster) -> Result<u8, String> {
    let [device, led] = menu!["settings-device-and-system", "device-led-brightness-medium"];
    coaster.step("enc 1", &device)?;
    coaster.step("btn click", &led)?;
    let peak = choose_led_brightness(coaster)?;

    let [brightness] = menu!["device-brightness-medium"];
    coaster.step("enc 1", &brightness)?;
    let [high, low, medium] = menu![
        "device-brightness-high",
        "device-brightness-low",
        "device-brightness-medium",
    ];
    for (option, contrast) in [(&high, "255"), (&low, "0"), (&medium, "128")] {
        coaster.step("btn click", option)?;
        expect_contrast(coaster, contrast)?;
    }

    let [timeout] = menu!["device-display-timeout-30"];
    coaster.step("enc 1", &timeout)?;
    let [m60, m5, m10, m15, m30] = menu![
        "device-display-timeout-60",
        "device-display-timeout-5",
        "device-display-timeout-10",
        "device-display-timeout-15",
        "device-display-timeout-30",
    ];
    for option in [&m60, &m5, &m10, &m15, &m30, &m60, &m5] {
        coaster.step("btn click", option)?;
    }

    // The images have the default timeout in the row below
    let [medium, high] = [medium, high].map(|image| Reference {
        rows: ABOVE_TIMEOUT,
        ..image
    });
    coaster.step("enc -1", &medium)?;
    coaster.step("btn click", &high)?;
    expect_contrast(coaster, "255")?;

    coaster.step("enc 4", EMPTY_LIMIT.item)?;
    EMPTY_LIMIT.look_and_cancel(coaster)?;
    expect_stored(coaster, "empty-limit", "unset", "after Cancel")?;
    EMPTY_LIMIT.enter(coaster, &[0, 1, 5])?;

    let [back, exit] = menu!["device-back", "settings-exit"];
    coaster.step("enc 6", &back)?;
    coaster.step("btn click", &device)?;
    coaster.step("enc 2", &exit)?;
    coaster.step("btn click", &WAITING)?;
    Ok(peak)
}

/// Ends with High, and gives the brightest light that the LEDs then have.
fn choose_led_brightness(coaster: &mut Coaster) -> Result<u8, String> {
    let [high, max, off, low, medium] = menu![
        "device-led-brightness-high",
        "device-led-brightness-max",
        "device-led-brightness-off",
        "device-led-brightness-low",
        "device-led-brightness-medium",
    ];
    let mut peaks = Vec::new();
    for option in [&high, &max, &off, &low, &medium, &high] {
        coaster.step("btn click", option)?;
        peaks.push(led_peak(coaster)?);
    }
    let [high, max, off, low, medium, again] = peaks[..] else {
        unreachable!("there is one for each option");
    };
    let in_order = [off, low, medium, high, max];
    if off != 0 || !in_order.is_sorted_by(|a, b| a < b) || again.abs_diff(high) > 1 {
        return Err(format!(
            "the LEDs are not brighter with each step from Off to Max: {in_order:?}, then {again} with High"
        ));
    }
    Ok(again)
}

/// The brightest part of any colour. In the menu, the LEDs have a steady colour.
fn led_peak(coaster: &mut Coaster) -> Result<u8, String> {
    // The LEDs get the new brightness with their next update
    coaster.pause(Duration::from_millis(200))?;
    let mut peak = 0;
    // One LED can switch between two neighbouring steps
    for _ in 0..5 {
        for colour in coaster.send("led get")?.join(" ").split(' ') {
            let colour = u32::from_str_radix(colour, 16);
            let colour = colour.map_err(|_| "the colours of the LEDs cannot be read")?;
            peak = colour.to_be_bytes().into_iter().fold(peak, u8::max);
        }
        coaster.pause(Duration::from_millis(20))?;
    }
    Ok(peak)
}

/// Waits until the display was sent this contrast.
fn expect_contrast(coaster: &mut Coaster, wanted: &str) -> Result<(), String> {
    let end = coaster.time() + Duration::from_secs(2);
    loop {
        // The command is refused while a picture is being sent
        let contrast = coaster.value("display info", "contrast");
        if contrast.as_deref() == Ok(wanted) {
            return Ok(());
        }
        if coaster.time() > end {
            return Err(format!("the contrast is not {wanted}: {contrast:?}"));
        }
        coaster.pause(Duration::from_millis(50))?;
    }
}

/// The settings that were chosen are in use again.
fn check_after_restart(coaster: &mut Coaster, peak: u8) -> Result<(), String> {
    expect_contrast(coaster, "255")?;
    expect_status(coaster, "mode", "hourly")?;
    expect_status(coaster, "target-rate", "240.0")?;
    open_menu(coaster)?;
    let after = led_peak(coaster)?;
    if after.abs_diff(peak) > 1 {
        return Err(format!(
            "the LEDs have a brightness of {after} after the restart, not {peak}"
        ));
    }
    let [exit] = menu!["settings-exit"];
    coaster.step("enc -1", &exit)
}

/// Leaves the menu, and waits until the display goes blank.
fn check_timeout(coaster: &mut Coaster) -> Result<(), String> {
    const TIMEOUT: f64 = 300.0;
    let last_input = coaster.time();
    coaster.step("btn click", &WAITING)?;
    let after = loop {
        let after = (coaster.time() - last_input).as_secs_f64();
        // The firmware clears the display, and does not switch it off
        if !coaster.screen()?.pixels.contains(&1) {
            break after;
        }
        if after > TIMEOUT + 5.0 {
            return Err(format!("the display is still on after {after:.1} s"));
        }
        coaster.pause(Duration::from_millis(100))?;
    };
    if after < TIMEOUT - 5.0 {
        return Err(format!("the display went off after only {after:.1} s"));
    }
    coaster.note(format!(
        "the display went off {after:.1} s after the last input"
    ));
    // This only turns the display back on
    coaster.step("enc 1", &WAITING)
}

/// With the default limit of 30 g, 40 g would be a vessel, and the 25 g after the fault what is left in it.
fn check_empty_limit(coaster: &mut Coaster) -> Result<(), String> {
    put_on(coaster, 60.0)?;
    put_on(coaster, 40.0)?;
    coaster.send("fault scale on")?;
    put_on(coaster, 25.0)?;
    expect_substate(coaster, "Error", "with a scale fault")?;
    coaster.send("fault scale off")?;
    coaster.pause(Duration::from_secs(5))?;
    expect_substate(coaster, "VesselRemoved", "after the scale fault")
}
