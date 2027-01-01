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

//! CT-LED, in part: the light for each level, and how parts of a light step are shown. LED-02, SET-08.

mod common;

use common::leds::{DITHER_FRAMES, LED_COUNT};
use smart_leds::RGB8;
use smartcoaster_core::led::light::{Dither, Light, pulse, rainbow, rotating};
use smartcoaster_test_macros::req;

/// 65535 is full light, or 255 steps
const LIGHT_IN_A_STEP: f64 = 65_535.0 / 255.0;
const FULL: u16 = u16::MAX;

fn cycle(part: f64) -> u32 {
    (part * 4_294_967_296.0) as u32
}

#[test]
#[req("SET-08")]
fn light_follows_the_eye() {
    let mut last = 0;
    for level in 0..=FULL {
        let Light([light, ..]) = Light::from_levels([level; 3], 255);
        let exact = (f64::from(level) / 65_535.0).powf(2.8) * 65_535.0;
        let off_by = (f64::from(light) - exact).abs();
        assert!(off_by < LIGHT_IN_A_STEP / 16.0, "{light} at {level}");
        assert!(light >= last, "darker at {level}");
        last = light;
    }
    assert_eq!(last, FULL);
}

#[test]
#[req("LED-02", "SET-08")]
fn each_part_of_a_step_is_shown_within_four_frames() {
    for light in 0..=FULL {
        for led in 0..DITHER_FRAMES {
            let mut dither = Dither::new(led);
            let mut frames = || [0; DITHER_FRAMES].map(|_| dither.next(Light([light; 3])).r);
            let first = frames();
            assert_eq!(first, frames(), "it does not repeat");
            let sum: u16 = first.iter().copied().map(u16::from).sum();
            let average = f64::from(sum) / DITHER_FRAMES as f64;
            let exact = f64::from(light) / LIGHT_IN_A_STEP;
            assert!((average - exact).abs() <= 0.13, "{average}, not {exact}");
            let (low, high) = (first.iter().min().unwrap(), first.iter().max().unwrap());
            assert!(high - low <= 1, "{first:?}");
        }
    }
}

#[test]
#[req("LED-02")]
fn leds_do_not_all_change_in_the_same_frame() {
    // A quarter of a step
    let light = Light([(LIGHT_IN_A_STEP / 4.0) as u16; 3]);
    let mut ring: [Dither; LED_COUNT] = core::array::from_fn(Dither::new);
    for _ in 0..DITHER_FRAMES {
        let lit = ring.iter_mut().map(|led| led.next(light));
        assert_eq!(lit.filter(|led| led.r == 1).count(), LED_COUNT / 4);
    }
}

#[test]
#[req("LED-02")]
fn black_and_full_do_not_change() {
    let mut dither = Dither::new(3);
    for _ in 0..DITHER_FRAMES {
        let black = Light::new(RGB8::new(0, 0, 0), 255);
        assert_eq!(dither.next(black), RGB8::new(0, 0, 0));
    }
    for _ in 0..DITHER_FRAMES {
        let white = Light::new(RGB8::new(255, 255, 255), 255);
        assert_eq!(dither.next(white), RGB8::new(255, 255, 255));
    }
}

#[test]
#[req("LED-01", "LED-02")]
fn patterns_have_the_right_shape() {
    let near = |level: u16, expected: f64| {
        let off_by = f64::from(level) / 65_535.0 - expected;
        assert!(off_by.abs() < 0.001, "{level}, not {expected}");
    };
    for (part, level) in [
        (0.0, 1.0),
        (0.125, 1.0),
        (0.25, 1.0),
        (0.375, 0.5),
        (0.5, 0.0),
        (0.625, 0.5),
        (0.75, 1.0),
        (0.875, 1.0),
    ] {
        near(rotating(cycle(part)), level);
    }
    for (part, level) in [(0.0, 0.0), (0.25, 0.5), (0.5, 1.0), (0.75, 0.5)] {
        near(pulse(cycle(part)), level);
    }
    for (part, levels) in [
        (0.0, [1.0, 0.0, 0.0]),
        (1.0 / 12.0, [1.0, 0.5, 0.0]),
        (1.0 / 6.0, [1.0, 1.0, 0.0]),
        (1.0 / 3.0, [0.0, 1.0, 0.0]),
        (0.5, [0.0, 1.0, 1.0]),
        (0.75, [0.5, 0.0, 1.0]),
    ] {
        let shown = rainbow(cycle(part));
        shown.into_iter().zip(levels).for_each(|(a, b)| near(a, b));
    }
}
