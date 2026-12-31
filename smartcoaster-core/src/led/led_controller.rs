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

use crate::led::led_control::{LedArrayMode, LedControl, LedOutput};
use crate::led::light::{Dither, Light, pulse, rainbow, rotating};
use crate::logging::{Debug2Format, warn};
use crate::storage::settings::{SettingValue, SettingsAccessor, SettingsAccessorId};
use embassy_time::Instant;
use smart_leds::RGB8;

const DEFAULT_BRIGHTNESS: u8 = 128;

/// A whole turn of the animation is 2^32, so that the position wraps round by itself
const TURN: f32 = 4_294_967_296.0;
const MICROSECONDS_PER_SECOND: f32 = 1_000_000.0;

const BLACK: RGB8 = RGB8::new(0, 0, 0);

pub struct LedController<const LED_COUNT: usize, OUT, SA>
where
    OUT: LedOutput<LED_COUNT>,
    SA: SettingsAccessor,
{
    output: OUT,
    array_mode: LedArrayMode,
    position: u32,
    /// How far the animation moves in a microsecond, times 2^16
    step: u32,
    /// How far round the animation each LED is from the one before
    spacing: u32,
    base_colour: RGB8,
    brightness: u8,
    dither: [Dither; LED_COUNT],
    last_update: Instant,
    settings: SA,
}

impl<const LED_COUNT: usize, OUT, SA> LedControl for LedController<LED_COUNT, OUT, SA>
where
    OUT: LedOutput<LED_COUNT>,
    SA: SettingsAccessor,
{
    fn set_mode(&mut self, mode: LedArrayMode) {
        self.array_mode = mode;
        match self.array_mode {
            LedArrayMode::RainbowWheel { speed, repetitions } => {
                self.set_speed_factor(speed);
                self.set_repetition_factor(repetitions);
            }
            LedArrayMode::SingleColourWheel {
                colour,
                speed,
                repetitions,
            } => {
                self.set_speed_factor(speed);
                self.set_repetition_factor(repetitions);
                self.base_colour = colour;
            }
            LedArrayMode::Pulse { colour, speed } => {
                self.set_speed_factor(speed);
                self.base_colour = colour;
            }
            LedArrayMode::StaticColour { colour } => {
                self.base_colour = colour;
            }
            LedArrayMode::Off => self.base_colour = BLACK,
            LedArrayMode::Test {} => self.set_speed_factor(0.1),
        }
    }

    /// Speed is in cycles per second. In a cycle, each LED goes through all that the pattern shows
    fn set_speed_factor(&mut self, speed: f32) {
        self.step = (speed * (TURN * 65_536.0 / MICROSECONDS_PER_SECOND)) as u32;
    }

    fn set_repetition_factor(&mut self, repetition_factor: f32) {
        self.spacing = (repetition_factor * (TURN / LED_COUNT as f32)) as u32;
    }

    async fn set_brightness(&mut self, brightness: u8) {
        self.brightness = brightness;
        let _ = self
            .settings
            .save_setting(
                SettingsAccessorId::SystemLedBrightness,
                SettingValue::SmallUInt(brightness),
            )
            .await
            .map_err(|e| warn!("Failed to store LED brightness: {:?}", Debug2Format(&e)));
    }

    async fn led_update(&mut self) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_update).as_micros();
        self.last_update = now;
        // Only the part of a turn is kept, so the position goes round by itself
        let moved = u64::from(self.step).wrapping_mul(elapsed) >> 16;
        self.position = self.position.wrapping_add(moved as u32);

        let mut colours = [BLACK; LED_COUNT];
        let full = Light::new(self.base_colour, self.brightness);
        for (index, colour) in colours.iter_mut().enumerate() {
            let light = self.light(index, full);
            *colour = self.dither[index].next(light);
        }
        self.output.write(&colours).await;
    }
}

impl<const LED_COUNT: usize, OUT, SA> LedController<LED_COUNT, OUT, SA>
where
    OUT: LedOutput<LED_COUNT>,
    SA: SettingsAccessor,
{
    pub async fn new(output: OUT, settings: SA) -> Self {
        let mut s = Self {
            output,
            array_mode: LedArrayMode::Off,
            position: 0,
            step: 0,
            spacing: 0,
            base_colour: BLACK,
            brightness: DEFAULT_BRIGHTNESS,
            dither: core::array::from_fn(Dither::new),
            last_update: Instant::now(),
            settings,
        };
        s.brightness = s.get_stored_brightness().await;
        s
    }

    async fn get_stored_brightness(&self) -> u8 {
        if let Some(result) = self
            .settings
            .get_setting(SettingsAccessorId::SystemLedBrightness)
            .await
        {
            return match result {
                SettingValue::SmallUInt(v) => v,
                _ => DEFAULT_BRIGHTNESS,
            };
        }
        DEFAULT_BRIGHTNESS
    }

    /// What one LED shows now. `full` is the light of the pattern's colour.
    fn light(&self, index: usize, full: Light) -> Light {
        let place = self
            .position
            .wrapping_add(self.spacing.wrapping_mul(index as u32));
        match self.array_mode {
            LedArrayMode::Off | LedArrayMode::StaticColour { .. } => full,
            LedArrayMode::SingleColourWheel { .. } => full.dimmed(rotating(place)),
            LedArrayMode::Pulse { .. } => full.dimmed(pulse(self.position)),
            LedArrayMode::RainbowWheel { .. } => {
                Light::from_levels(rainbow(place), self.brightness)
            }
            LedArrayMode::Test {} => Light::new(self.test_colour(index), self.brightness),
        }
    }

    /// One LED at a time goes round the ring, in each colour in turn
    fn test_colour(&self, index: usize) -> RGB8 {
        const COLOURS: [RGB8; 3] = [
            RGB8::new(255, 0, 0),
            RGB8::new(0, 255, 0),
            RGB8::new(0, 0, 255),
        ];
        let steps = (COLOURS.len() * LED_COUNT) as u64;
        let step = ((u64::from(self.position) * steps) >> 32) as usize;
        if step % LED_COUNT == index {
            COLOURS[step / LED_COUNT]
        } else {
            BLACK
        }
    }
}
