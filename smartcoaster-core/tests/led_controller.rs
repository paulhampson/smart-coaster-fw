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

mod common;

use common::{MemorySettings, run_slowly, wait_ms};
use smart_leds::RGB8;
use smartcoaster_core::led::led_control::{LedArrayMode, LedControl, LedOutput};
use smartcoaster_core::led::led_controller::LedController;
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_test_macros::req;
use std::cell::RefCell;

const LED_COUNT: usize = 12;
const FULL_BRIGHTNESS: u8 = 255;

const BLACK: RGB8 = RGB8::new(0, 0, 0);
const RED: RGB8 = RGB8::new(255, 0, 0);
const GREEN: RGB8 = RGB8::new(0, 255, 0);
const BLUE: RGB8 = RGB8::new(0, 0, 255);

type Frame = [RGB8; LED_COUNT];

#[derive(Default)]
struct Ring(RefCell<Vec<Frame>>);

impl LedOutput<LED_COUNT> for &Ring {
    async fn write(&mut self, colours: &Frame) {
        self.0.borrow_mut().push(*colours);
    }
}

fn brightness(value: u8) -> MemorySettings {
    MemorySettings::with(&[(
        SettingsAccessorId::SystemLedBrightness,
        SettingValue::SmallUInt(value),
    )])
}

/// Shows `mode` and returns one frame for each time in `at_ms`, counted from the first frame.
fn frames(mode: LedArrayMode, settings: &MemorySettings, at_ms: &[u64]) -> Vec<Frame> {
    let ring = Ring::default();
    run_slowly(async {
        let mut controller = LedController::new(&ring, settings).await;
        controller.set_mode(mode);
        let mut now = 0;
        for time in at_ms {
            wait_ms(time - now).await;
            now = *time;
            // The first update moves the animation on, and the second one shows it
            if now > 0 {
                controller.led_update().await;
                ring.0.borrow_mut().pop();
            }
            controller.led_update().await;
        }
    });
    ring.0.take()
}

/// The LEDs that are not black
fn lit(frame: &Frame) -> Vec<(usize, RGB8)> {
    let leds = frame.iter().copied().enumerate();
    leds.filter(|(_, colour)| *colour != BLACK).collect()
}

#[test]
#[req("LED-02")]
fn off_and_static_colour_fill_the_ring() {
    let settings = brightness(FULL_BRIGHTNESS);
    assert_eq!(
        frames(LedArrayMode::Off, &settings, &[0]),
        [[BLACK; LED_COUNT]]
    );
    let colour = RGB8::new(255, 0, 255);
    assert_eq!(
        frames(LedArrayMode::StaticColour { colour }, &settings, &[0, 1000]),
        [[colour; LED_COUNT]; 2]
    );
}

#[test]
#[req("SET-08")]
fn brightness_comes_from_settings_and_is_gamma_corrected() {
    let mode = || LedArrayMode::StaticColour { colour: RED };
    let red = |settings: &MemorySettings| frames(mode(), settings, &[0])[0][0].r;
    assert_eq!(red(&brightness(0)), 0);
    assert_eq!(red(&brightness(64)), 5);
    assert_eq!(red(&brightness(128)), 37);
    assert_eq!(red(&brightness(255)), 255);
    // Nothing stored, or the wrong kind of value: the default, 128
    assert_eq!(red(&MemorySettings::default()), 37);
    let wrong_kind = [(
        SettingsAccessorId::SystemLedBrightness,
        SettingValue::UInt(255),
    )];
    assert_eq!(red(&MemorySettings::with(&wrong_kind)), 37);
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
    let frames = frames(
        mode,
        &brightness(FULL_BRIGHTNESS),
        &[0, 500, 1000, 1500, 1990],
    );
    for frame in &frames {
        assert_eq!(*frame, [frame[0]; LED_COUNT], "all LEDs are the same");
        assert_eq!((frame[0].r, frame[0].g), (0, 0));
    }
    let blue: Vec<u8> = frames.iter().map(|frame| frame[0].b).collect();
    assert_eq!(blue[0], 0);
    assert_eq!(blue[2], 255);
    assert!((30..45).contains(&blue[1]), "{blue:?}"); // half way, after gamma correction
    assert!((30..45).contains(&blue[3]), "{blue:?}");
    assert_eq!(blue[4], 0);
}

#[test]
#[req("LED-02")]
fn single_colour_wheel_turns() {
    let mode = LedArrayMode::SingleColourWheel {
        colour: GREEN,
        speed: 0.5,
        repetitions: 1.0,
    };
    let frames = frames(mode, &brightness(FULL_BRIGHTNESS), &[0, 1000]);
    let brightest = |frame: &Frame| {
        assert!(frame.iter().all(|led| (led.r, led.b) == (0, 0)));
        (0..LED_COUNT).max_by_key(|led| frame[*led].g).unwrap()
    };
    assert_eq!(frames[0][0], GREEN);
    assert_eq!(brightest(&frames[0]), 0);
    assert_eq!(brightest(&frames[1]), LED_COUNT / 2, "after half a turn");
}

#[test]
#[req("LED-02")]
fn rainbow_wheel_turns() {
    let mode = LedArrayMode::RainbowWheel {
        speed: 0.5,
        repetitions: 1.0,
    };
    let frames = frames(mode, &brightness(FULL_BRIGHTNESS), &[0, 1000]);
    assert_eq!(frames[0][0], RED);
    assert_eq!(frames[0][LED_COUNT - 1], RED, "the ends meet");
    let mut colours = frames[0][1..].to_vec();
    colours.sort_by_key(|colour| (colour.r, colour.g, colour.b));
    colours.dedup();
    assert_eq!(colours.len(), LED_COUNT - 1, "all the others differ");
    // Half a turn on, the first LED is on the other side of the colour wheel, at cyan
    let first = frames[1][0];
    assert!(first.r < 5 && first.g > 200 && first.b > 200, "{first:?}");
}

#[test]
#[req("LED-02")]
fn test_pattern_moves_one_led_round_in_each_colour() {
    let times = [0, 3200, 3400, 6600, 6750, 9900];
    let frames = frames(LedArrayMode::Test {}, &brightness(FULL_BRIGHTNESS), &times);
    let lit: Vec<_> = frames.iter().map(lit).collect();
    let last = LED_COUNT - 1;
    assert_eq!(
        lit,
        [
            [(0, RED)],
            [(last, RED)],
            [(0, GREEN)],
            [(last, GREEN)],
            [(0, BLUE)],
            [(last, BLUE)],
        ]
    );
}
