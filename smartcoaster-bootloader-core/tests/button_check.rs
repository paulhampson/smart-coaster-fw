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

//! XFR, in part: the button check at power-on, with a fake pin and a virtual clock. BOOT-01.

use core::convert::Infallible;
use core::pin::pin;
use core::task::{Context, Poll, Waker};
use embassy_time::{Duration, Instant, MockDriver};
use embedded_hal::digital::{ErrorType, InputPin};
use smartcoaster_bootloader_core::button_check::held_at_power_on;
use smartcoaster_test_macros::req;
use std::sync::{Mutex, PoisonError};

/// The clock is shared by the whole program, so the tests take turns.
static CLOCK: Mutex<()> = Mutex::new(());

/// A button that is pressed, which pulls its pin low, for part of the time.
struct Button {
    pressed_from: Instant,
    released_at: Instant,
}

impl ErrorType for Button {
    type Error = Infallible;
}

impl InputPin for Button {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        self.is_low().map(|low| !low)
    }

    fn is_low(&mut self) -> Result<bool, Infallible> {
        Ok((self.pressed_from..self.released_at).contains(&Instant::now()))
    }
}

#[derive(Debug)]
struct Outcome {
    held: bool,
    took_ms: u64,
    prompts: usize,
}

/// Runs the check with the button pressed and released at these times after power-on.
fn check(pressed_from_ms: u64, released_at_ms: u64) -> Outcome {
    let _turn = CLOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let power_on = Instant::now();
    let mut button = Button {
        pressed_from: power_on + Duration::from_millis(pressed_from_ms),
        released_at: power_on + Duration::from_millis(released_at_ms),
    };
    let mut prompts = 0;

    let held = {
        let mut check = pin!(held_at_power_on(&mut button, || prompts += 1));
        loop {
            if let Poll::Ready(held) = check.as_mut().poll(&mut Context::from_waker(Waker::noop()))
            {
                break held;
            }
            assert!(power_on.elapsed() < Duration::from_secs(10), "no end");
            MockDriver::get().advance(Duration::from_millis(1));
        }
    };
    Outcome {
        held,
        took_ms: power_on.elapsed().as_millis(),
        prompts,
    }
}

#[test]
#[req("BOOT-01")]
fn holding_for_two_seconds_starts_update_mode() {
    for released_at_ms in [2001, 5000] {
        let outcome = check(0, released_at_ms);
        assert!(outcome.held, "{released_at_ms}: {outcome:?}");
        assert_eq!(outcome.took_ms, 2000, "{released_at_ms}");
        assert!(outcome.prompts > 0, "{released_at_ms}: no prompt was shown");
    }
}

#[test]
#[req("BOOT-01")]
fn releasing_early_starts_the_application() {
    for released_at_ms in [1, 49, 50, 1000, 1949, 1999] {
        let outcome = check(0, released_at_ms);
        assert!(!outcome.held, "{released_at_ms}: {outcome:?}");
        // The button is read every 50 ms
        let delay = outcome.took_ms - released_at_ms;
        assert!(delay < 50, "{released_at_ms}: {outcome:?}");
    }
}

#[test]
#[req("BOOT-01")]
fn the_application_starts_at_once_if_the_button_is_not_pressed() {
    for pressed_from_ms in [1, 10_000] {
        let outcome = check(pressed_from_ms, 20_000);
        assert!(!outcome.held, "{pressed_from_ms}: {outcome:?}");
        assert_eq!((outcome.took_ms, outcome.prompts), (0, 0));
    }
}
