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
