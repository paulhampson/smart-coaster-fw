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

//! How much light each LED gives, in finer steps than the LEDs have.
//!
//! A level is how bright something looks, and light is what the LED has to give for it. Both go from 0 to 65535. There
//! are no floating-point sums here, because this runs for every LED in every frame.

use smart_leds::RGB8;

/// The light for a level is the level to the power of 2.8
const TABLE_STEPS: usize = 256;
static LIGHT_FOR_LEVEL: [u16; TABLE_STEPS + 1] = light_table();

const fn light_table() -> [u16; TABLE_STEPS + 1] {
    let mut table = [0; TABLE_STEPS + 1];
    let mut i = 1;
    while i <= TABLE_STEPS {
        let level = i as f64 / TABLE_STEPS as f64;
        // The fifth root, by Newton's method
        let mut root = 1.0;
        let mut round = 0;
        while round < 40 {
            root = (4.0 * root + level / (root * root * root * root)) / 5.0;
            round += 1;
        }
        // 2.8 is 2 + 4/5
        let light = level * level * root * root * root * root;
        table[i] = (light * u16::MAX as f64 + 0.5) as u16;
        i += 1;
    }
    table
}

fn light_for_level(level: u16) -> u16 {
    let index = usize::from(level >> 8);
    let (low, high) = (
        u32::from(LIGHT_FOR_LEVEL[index]),
        u32::from(LIGHT_FOR_LEVEL[index + 1]),
    );
    // So that 65535 is all the way to the next entry
    let part = u32::from(level & 0xFF) + u32::from(level == u16::MAX);
    (low + (((high - low) * part) >> 8)) as u16
}

fn level(value: u8) -> u16 {
    u16::from(value) * 257
}

/// From 0 to 65536, so that full is a whole one
fn whole(value: u16) -> u32 {
    u32::from(value) + u32::from(value >> 15)
}

/// `a` times `b`, where 65535 is one
fn scale(a: u16, b: u16) -> u16 {
    ((u32::from(a) * whole(b)) >> 16) as u16
}

/// The light of the red, green and blue parts of an LED
#[derive(Clone, Copy)]
pub struct Light(pub [u16; 3]);

impl Light {
    pub fn new(colour: RGB8, brightness: u8) -> Self {
        Self::from_levels(
            [level(colour.r), level(colour.g), level(colour.b)],
            brightness,
        )
    }

    pub fn from_levels(levels: [u16; 3], brightness: u8) -> Self {
        Self(levels.map(light_for_level)).dimmed(level(brightness))
    }

    /// The same colour at another level
    pub fn dimmed(self, level: u16) -> Self {
        let light = light_for_level(level);
        Self(self.0.map(|part| scale(part, light)))
    }
}

/// The level falls steadily from full to nothing in half a cycle, and comes back in the other half.
fn wave(position: u32) -> u16 {
    let half = (position >> 15) as u16;
    if position < 1 << 31 { !half } else { half }
}

/// The level of an LED in a rotating pattern: full for half of the cycle, then down to nothing and back.
///
/// So half of the LEDs are always fully lit, to get enough light to the edge of the enclosure.
pub fn rotating(position: u32) -> u16 {
    wave(position).saturating_mul(2)
}

/// The level of a pulse, from nothing to full and back
pub fn pulse(position: u32) -> u16 {
    !wave(position)
}

/// The levels of the pure colour at a position on the colour wheel. Red is at the start, then green and blue
pub fn rainbow(position: u32) -> [u16; 3] {
    const THIRD: u32 = u32::MAX / 3;
    const FULL: u32 = u16::MAX as u32;
    [0, THIRD, 2 * THIRD].map(|centre| {
        // Full for a sixth of a cycle either way. Then it falls to nothing over the next sixth
        let level = u32::from(wave(position.wrapping_sub(centre))) * 3;
        level.saturating_sub(FULL).min(FULL) as u16
    })
}

/// How many parts of a light step are shown. 1 turns dithering off.
///
/// The pattern repeats after this many frames. With 240 frames a second, more parts could be seen to flicker.
const PARTS_OF_A_STEP: u16 = 4;

/// Shows parts of a light step by changing between two steps from frame to frame, for one LED.
#[derive(Clone, Copy)]
pub struct Dither([u16; 3]);

impl Dither {
    /// The LEDs start at different places in the pattern, so that they do not all change in the same frame.
    pub fn new(led: usize) -> Self {
        Self([0, 1, 2].map(|part| (led as u16 + part) % PARTS_OF_A_STEP))
    }

    /// The colour to send in the next frame
    pub fn next(&mut self, light: Light) -> RGB8 {
        const FULL: u32 = u8::MAX as u32 * PARTS_OF_A_STEP as u32;
        let mut colour = [0; 3];
        for ((colour, left_over), light) in colour.iter_mut().zip(&mut self.0).zip(light.0) {
            let parts = (whole(light) * FULL + (1 << 15)) >> 16;
            let sum = parts as u16 + *left_over;
            *colour = (sum / PARTS_OF_A_STEP) as u8;
            *left_over = sum % PARTS_OF_A_STEP;
        }
        colour.into()
    }
}
