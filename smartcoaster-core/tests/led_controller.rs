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

//! CT-LED, in part: the colours sent to the LED ring for each pattern. LED-02, SET-08.
//!
//! Colours are added up over four frames, because parts of a step are shown by changing between two steps.

mod common;

use common::leds::{DARK, DITHER_FRAMES, LED_COUNT, Ring, Shown, exact, is_exact, seen};
use common::{MemorySettings, run_slowly, wait_ms};
use smart_leds::RGB8;
use smartcoaster_core::led::led_control::{LedArrayMode, LedControl};
use smartcoaster_core::led::led_controller::LedController;
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_test_macros::req;

const FULL_BRIGHTNESS: u8 = 255;

const RED: RGB8 = RGB8::new(255, 0, 0);
const GREEN: RGB8 = RGB8::new(0, 255, 0);
const BLUE: RGB8 = RGB8::new(0, 0, 255);

fn brightness(value: u8) -> MemorySettings {
    MemorySettings::with(&[(
        SettingsAccessorId::SystemLedBrightness,
        SettingValue::SmallUInt(value),
    )])
}

/// Shows `mode` and returns what is seen at each time in `at_ms`, counted from the start.
fn shown_at(
    mode: LedArrayMode,
    settings: &MemorySettings,
    at_ms: &[u64],
) -> Vec<[Shown; LED_COUNT]> {
    let ring = Ring::default();
    run_slowly(async {
        let mut controller = LedController::new(&ring, settings).await;
        controller.set_mode(mode);
        let mut now = 0;
        for time in at_ms {
            // The first update moves the animation on, and the others show it
            if *time > now {
                wait_ms(time - now).await;
                now = *time;
                controller.led_update().await;
                ring.0.borrow_mut().pop();
            }
            for _ in 0..DITHER_FRAMES {
                controller.led_update().await;
            }
        }
    });
    seen(&ring.0.take())
}

/// Checks every LED against a colour
#[track_caller]
fn check_all(leds: &[Shown; LED_COUNT], colour: RGB8, brightness: u8) {
    for led in leds {
        assert!(
            is_exact(*led, colour, brightness),
            "{led:?} is not {:?}",
            exact(colour, brightness)
        );
    }
}

/// The LEDs that are not dark
fn lit(leds: &[Shown; LED_COUNT]) -> Vec<(usize, Shown)> {
    let leds = leds.iter().copied().enumerate();
    leds.filter(|(_, shown)| *shown != DARK).collect()
}

/// The LEDs that show a colour at full brightness, to within 1%. The clock of the tests moves on by 1 ms at a time, so an
/// LED may just have started to fade
fn full(leds: &[Shown; LED_COUNT], colour: RGB8) -> Vec<usize> {
    (0..LED_COUNT)
        .filter(|led| {
            let parts = leds[*led].into_iter().zip(exact(colour, FULL_BRIGHTNESS));
            parts
                .into_iter()
                .all(|(shown, exact)| (f64::from(shown) - exact).abs() <= exact / 100.0 + 1.0)
        })
        .collect()
}

#[test]
#[req("LED-02")]
fn off_and_static_colour_fill_the_ring() {
    let settings = brightness(FULL_BRIGHTNESS);
    let off = shown_at(LedArrayMode::Off, &settings, &[0]);
    assert_eq!(off, [[DARK; LED_COUNT]]);
    let colour = RGB8::new(255, 0, 255);
    let steady = shown_at(LedArrayMode::StaticColour { colour }, &settings, &[0, 1000]);
    assert_eq!(steady, [[[1020, 0, 1020]; LED_COUNT]; 2]);
}

#[test]
#[req("SET-08")]
fn brightness_comes_from_settings_and_is_gamma_corrected() {
    let mode = || LedArrayMode::StaticColour { colour: RED };
    let shown = |settings: &MemorySettings| shown_at(mode(), settings, &[0])[0];
    assert_eq!(shown(&brightness(0)), [DARK; LED_COUNT]);
    for value in [64, 75, 128, 200, 255] {
        check_all(&shown(&brightness(value)), RED, value);
    }
    // Nothing stored, or the wrong kind of value: the default, 128
    check_all(&shown(&MemorySettings::default()), RED, 128);
    let wrong_kind = [(
        SettingsAccessorId::SystemLedBrightness,
        SettingValue::UInt(255),
    )];
    check_all(&shown(&MemorySettings::with(&wrong_kind)), RED, 128);
}

#[test]
#[req("LED-02", "SET-08")]
fn colours_are_kept_at_every_brightness() {
    for value in [75, 128, 200, 255] {
        for colour in [
            RGB8::new(50, 168, 82),
            RGB8::new(245, 203, 66),
            RGB8::new(227, 54, 54),
            RGB8::new(191, 64, 191),
        ] {
            let shown = shown_at(
                LedArrayMode::StaticColour { colour },
                &brightness(value),
                &[0],
            );
            check_all(&shown[0], colour, value);
        }
    }
}

/// How many colours an LED shows between dark and full
fn colours_in_a_fade(colour: RGB8, value: u8) -> usize {
    let mode = LedArrayMode::Pulse {
        colour,
        speed: 0.25,
    };
    let times: Vec<u64> = (0..2000).collect();
    let mut shown: Vec<Shown> = shown_at(mode, &brightness(value), &times)
        .into_iter()
        .map(|leds| leds[0])
        .collect();
    assert!(
        shown
            .windows(2)
            .all(|pair| (0..3).all(|part| pair[0][part] <= pair[1][part])),
        "a part gets darker on the way up"
    );
    shown.dedup();
    shown.len()
}

#[test]
#[req("LED-02", "SET-08")]
fn fades_are_smooth_at_low_brightness() {
    for (value, colour, at_least) in [
        (75, RGB8::new(50, 168, 82), 12),
        (75, RGB8::new(245, 203, 66), 49),
        (75, RGB8::new(227, 54, 54), 25),
        (128, RGB8::new(50, 168, 82), 54),
        (128, RGB8::new(245, 203, 66), 198),
        (128, RGB8::new(227, 54, 54), 109),
    ] {
        let colours = colours_in_a_fade(colour, value);
        assert!(colours >= at_least, "{colours} for {colour:?} at {value}");
    }
}

#[test]
#[req("SET-08")]
fn new_brightness_is_used_and_saved() {
    let ring = Ring::default();
    let settings = brightness(0);
    run_slowly(async {
        let mut controller = LedController::new(&ring, &settings).await;
        controller.set_mode(LedArrayMode::StaticColour { colour: GREEN });
        controller.set_brightness(FULL_BRIGHTNESS).await;
        controller.led_update().await;
    });
    assert_eq!(*ring.0.borrow(), [[GREEN; LED_COUNT]]);
    assert_eq!(
        settings.value(SettingsAccessorId::SystemLedBrightness),
        Some(SettingValue::SmallUInt(FULL_BRIGHTNESS))
    );
}

#[test]
#[req("LED-02")]
fn pulse_goes_from_dark_to_full_and_back() {
    let mode = LedArrayMode::Pulse {
        colour: BLUE,
        speed: 0.5,
    };
    let times = [0, 500, 1000, 1500, 1990, 2000, 2500];
    let shown = shown_at(mode, &brightness(FULL_BRIGHTNESS), &times);
    // Half way up as the eye sees it. The clock of the tests moves on by 1 ms at a time
    let half = |leds: &[Shown; LED_COUNT]| {
        assert_eq!(*leds, [leds[0]; LED_COUNT]);
        assert!((143..=150).contains(&leds[0][2]), "{:?}", leds[0]);
    };
    assert_eq!(shown[0], [DARK; LED_COUNT]);
    half(&shown[1]);
    check_all(&shown[2], BLUE, FULL_BRIGHTNESS);
    half(&shown[3]);
    assert_eq!(shown[4], [DARK; LED_COUNT]);
    // The next pulse follows without a pause
    assert_eq!(shown[5], [DARK; LED_COUNT]);
    half(&shown[6]);
}

#[test]
#[req("LED-02")]
fn single_colour_wheel_turns() {
    let mode = LedArrayMode::SingleColourWheel {
        colour: GREEN,
        speed: 0.5,
        repetitions: 1.0,
    };
    let shown = shown_at(mode, &brightness(FULL_BRIGHTNESS), &[0, 1000, 2000]);
    assert!(shown.iter().flatten().all(|led| (led[0], led[2]) == (0, 0)));
    // Half of the ring is at full brightness, and the middle of the other half is dark
    assert_eq!(full(&shown[0], GREEN), [0, 1, 2, 3, 9, 10, 11]);
    assert_eq!(shown[0][6], DARK);
    assert_eq!(full(&shown[1], GREEN), [3, 4, 5, 6, 7, 8, 9], "half a turn");
    assert_eq!(shown[1][0], DARK);
    assert_eq!(shown[2], shown[0], "a whole turn");
}

#[test]
#[req("LED-02")]
fn rainbow_wheel_turns() {
    let mode = LedArrayMode::RainbowWheel {
        speed: 0.5,
        repetitions: 1.0,
    };
    let shown = shown_at(mode, &brightness(FULL_BRIGHTNESS), &[0, 1000]);
    let expected = [
        (255, 0, 0),
        (255, 128, 0),
        (255, 255, 0),
        (128, 255, 0),
        (0, 255, 0),
        (0, 255, 128),
        (0, 255, 255),
        (0, 128, 255),
        (0, 0, 255),
        (128, 0, 255),
        (255, 0, 255),
        (255, 0, 128),
    ];
    let half = 0.5_f64.powf(2.8) * 1020.0;
    let near = |led: Shown, colour: (u8, u8, u8)| {
        let parts = led.into_iter().zip([colour.0, colour.1, colour.2]);
        parts.into_iter().all(|(shown, part)| match part {
            0 => shown <= 1,
            128 => (f64::from(shown) - half).abs() < 4.0,
            // The clock of the tests moves on by 1 ms at a time
            _ => shown >= 1010,
        })
    };
    for (led, colour) in expected.into_iter().enumerate() {
        assert!(near(shown[0][led], colour), "{:?}", shown[0]);
        // Half a turn on
        assert!(near(shown[1][(led + 6) % 12], colour), "{:?}", shown[1]);
    }
}

#[test]
#[req("LED-02")]
fn test_pattern_moves_one_led_round_in_each_colour() {
    let times = [0, 3200, 3400, 6600, 6750, 9900];
    let shown = shown_at(LedArrayMode::Test {}, &brightness(FULL_BRIGHTNESS), &times);
    let lit: Vec<_> = shown.iter().map(lit).collect();
    let last = LED_COUNT - 1;
    let (red, green, blue) = ([1020, 0, 0], [0, 1020, 0], [0, 0, 1020]);
    assert_eq!(
        lit,
        [
            [(0, red)],
            [(last, red)],
            [(0, green)],
            [(last, green)],
            [(0, blue)],
            [(last, blue)],
        ]
    );
}
