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

use embassy_rp::pio::Instance;
use embassy_rp::pio_programs::ws2812::PioWs2812;
use smart_leds::RGB8;
use smartcoaster_core::led::led_control::LedOutput;

/// The LED ring, driven by a PIO state machine
pub struct Ws2812Output<'a, P: Instance, const S: usize, const LED_COUNT: usize>(
    pub PioWs2812<'a, P, S, LED_COUNT>,
);

impl<P: Instance, const S: usize, const LED_COUNT: usize> LedOutput<LED_COUNT>
    for Ws2812Output<'_, P, S, LED_COUNT>
{
    async fn write(&mut self, colours: &[RGB8; LED_COUNT]) {
        self.0.write(colours).await;
    }
}
