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

//! The check of the button at power-on, which chooses between update mode and the application.

use crate::logging::info;
use core::convert::Infallible;
use embassy_time::{Duration, Timer};
use embedded_hal::digital::InputPin;

const CHECK_PERIOD: Duration = Duration::from_millis(50);
const HOLD_TIME: Duration = Duration::from_millis(2000);

/// Waits while the button is held, for up to 2 seconds. Returns true if it was held all that time, which means update
/// mode. Returns false at once if the button is not pressed. A pressed button pulls its pin low.
///
/// `show_hold_prompt` is called each time that the button is read again.
pub async fn held_at_power_on(
    button: &mut impl InputPin<Error = Infallible>,
    mut show_hold_prompt: impl FnMut(),
) -> bool {
    let Ok(pressed) = button.is_low();
    if !pressed {
        return false;
    }

    info!("Button pressed - checking for hold");
    for _ in 0..(HOLD_TIME.as_millis() / CHECK_PERIOD.as_millis()) {
        Timer::after(CHECK_PERIOD).await;
        show_hold_prompt();
        let Ok(released) = button.is_high();
        if released {
            info!("Button released early - continuing");
            return false;
        }
    }
    info!("Button held - entering DFU mode");
    true
}
