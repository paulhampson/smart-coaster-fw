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

//! A fake LED ring, which keeps every frame it is sent.

use smart_leds::RGB8;
use smartcoaster_core::led::led_control::LedOutput;
use std::cell::RefCell;

pub const LED_COUNT: usize = 12;

pub type Frame = [RGB8; LED_COUNT];

#[derive(Default)]
pub struct Ring(pub RefCell<Vec<Frame>>);

impl LedOutput<LED_COUNT> for &Ring {
    async fn write(&mut self, colours: &Frame) {
        self.0.borrow_mut().push(*colours);
    }
}

/// How often the LED task sends a frame
pub const FRAMES_PER_SECOND: usize = 240;
/// A part of a light step is shown by changing between two steps, in a pattern of this many frames.
pub const DITHER_FRAMES: usize = 4;

/// The red, green and blue light of an LED, added up over `DITHER_FRAMES` frames. So it is in quarters of a step.
pub type Shown = [u16; 3];

pub const DARK: Shown = [0; 3];

/// What the eye sees of the frames: groups of `DITHER_FRAMES`, added up.
pub fn seen(frames: &[Frame]) -> Vec<[Shown; LED_COUNT]> {
    let (groups, _) = frames.as_chunks::<DITHER_FRAMES>();
    groups
        .iter()
        .map(|group| {
            core::array::from_fn(|led| {
                let part = |of: fn(&RGB8) -> u8| {
                    group.iter().map(|frame| u16::from(of(&frame[led]))).sum()
                };
                [part(|c| c.r), part(|c| c.g), part(|c| c.b)]
            })
        })
        .collect()
}

/// The exact light for a colour at a brightness setting, in quarters of a step
pub fn exact(colour: RGB8, brightness: u8) -> [f64; 3] {
    [colour.r, colour.g, colour.b].map(|part| {
        let level = f64::from(part) / 255.0 * f64::from(brightness) / 255.0;
        level.powf(2.8) * 255.0 * DITHER_FRAMES as f64
    })
}

/// Whether each part is within a quarter of a step of its exact light
pub fn is_exact(shown: Shown, colour: RGB8, brightness: u8) -> bool {
    let pairs = shown.into_iter().zip(exact(colour, brightness));
    pairs
        .into_iter()
        .all(|(shown, exact)| (f64::from(shown) - exact).abs() <= 1.0)
}
