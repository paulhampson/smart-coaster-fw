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

use core::convert::Infallible;
use embassy_futures::select::{Either, select};
use embassy_time::{Duration, Timer};
use embedded_hal::digital::{InputPin, PinState};
use embedded_hal_async::digital::Wait;

/// Waits for a pin to settle. The pin must be one that cannot fail, as on a microcontroller.
pub struct Debouncer<P> {
    input: P,
    debounce_time: Duration,
}

#[allow(dead_code)]
impl<P> Debouncer<P>
where
    P: InputPin<Error = Infallible> + Wait,
{
    pub fn new(input: P, debounce: Duration) -> Self {
        Self {
            input,
            debounce_time: debounce,
        }
    }

    pub async fn debounce(&mut self) -> PinState {
        loop {
            let io_changed = select(
                self.input.wait_for_any_edge(),
                Timer::after(self.debounce_time),
            )
            .await;

            match io_changed {
                Either::First(_) => {
                    // edge detected, signal not yet stable for time required
                    continue;
                }
                Either::Second(_) => {
                    // timer completed, signal stable
                    let Ok(high) = self.input.is_high();
                    break high.into();
                }
            }
        }
    }

    pub async fn wait_for_first_rising_edge(&mut self) {
        let Ok(()) = self.input.wait_for_rising_edge().await;
    }

    pub async fn wait_for_first_falling_edge(&mut self) {
        let Ok(()) = self.input.wait_for_falling_edge().await;
    }

    pub async fn wait_for_change(&mut self) -> PinState {
        let starting_level = self.debounce().await;

        match starting_level {
            PinState::High => {
                self.wait_for_change_to(PinState::Low).await;
                PinState::Low
            }
            PinState::Low => {
                self.wait_for_change_to(PinState::High).await;
                PinState::High
            }
        }
    }

    pub async fn wait_for_change_to(&mut self, target_level: PinState) {
        loop {
            let Ok(()) = match target_level {
                PinState::High => self.input.wait_for_rising_edge().await,
                PinState::Low => self.input.wait_for_falling_edge().await,
            };

            if self.debounce().await == target_level {
                break;
            }
        }
    }

    pub async fn wait_until_stable(&mut self, target_level: PinState) {
        match target_level {
            PinState::High => {
                let Ok(()) = self.input.wait_for_high().await;
            }
            PinState::Low => {
                let Ok(()) = self.input.wait_for_low().await;
            }
        }
        while self.debounce().await != target_level {}
    }
}
