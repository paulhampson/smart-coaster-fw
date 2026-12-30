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

use smart_leds::RGB8;

pub enum LedArrayMode {
    Off,
    RainbowWheel {
        speed: f32,
        repetitions: f32,
    },
    SingleColourWheel {
        colour: RGB8,
        speed: f32,
        repetitions: f32,
    },
    Pulse {
        colour: RGB8,
        speed: f32,
    },
    StaticColour {
        colour: RGB8,
    },
    Test {},
}

/// A chain of LEDs that shows one colour for each LED
pub trait LedOutput<const LED_COUNT: usize> {
    async fn write(&mut self, colours: &[RGB8; LED_COUNT]);
}

pub trait LedControl {
    fn set_mode(&mut self, mode: LedArrayMode);
    fn set_speed_factor(&mut self, speed: f32);
    fn set_repetition_factor(&mut self, repetition_factor: f32);
    async fn set_brightness(&mut self, brightness: u8);
    async fn led_update(&mut self);
}
