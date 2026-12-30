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
use embassy_time::{Duration, Instant, Timer};
use embedded_hal::digital::{InputPin, PinState};
use embedded_hal_async::digital::Wait;

/// Follows the level of a pin, and ignores changes that do not last. The pin must be one that cannot fail, as on a
/// microcontroller.
///
/// It waits for levels, not edges, so a change that happens between two waits is still seen.
pub struct Debouncer<P> {
    input: P,
    debounce_time: Duration,
    /// `None` until the pin has settled for the first time
    settled: Option<Settled>,
    settling: Option<Settling>,
}

/// A level that has lasted for the debounce time.
#[derive(Clone, Copy)]
pub struct Settled {
    pub level: PinState,
    /// When the pin first moved towards this level, before any bounces
    pub since: Instant,
}

#[derive(Clone, Copy)]
struct Settling {
    level: PinState,
    since: Instant,
    ends: Instant,
}

impl<P> Debouncer<P>
where
    P: InputPin<Error = Infallible> + Wait,
{
    pub fn new(input: P, debounce: Duration) -> Self {
        Self {
            input,
            debounce_time: debounce,
            settled: None,
            settling: None,
        }
    }

    pub fn settled(&self) -> Option<Settled> {
        self.settled
    }

    /// Waits for the pin to settle at a new level. The first call gives the level that the pin starts at.
    ///
    /// Nothing is lost if this is cancelled and called again.
    pub async fn wait_for_change(&mut self) -> PinState {
        loop {
            let Some(settling) = self.settling else {
                let level = match self.settled {
                    Some(settled) => {
                        self.wait_for_level(!settled.level).await;
                        !settled.level
                    }
                    None => self.level(),
                };
                self.settle_at(level, Instant::now());
                continue;
            };

            let next = select(
                self.wait_for_level(!settling.level),
                Timer::at(settling.ends),
            )
            .await;
            match next {
                Either::First(()) => self.settle_at(!settling.level, settling.since),
                Either::Second(()) => {
                    self.settling = None;
                    if self.settled.map(|settled| settled.level) != Some(settling.level) {
                        self.settled = Some(Settled {
                            level: settling.level,
                            since: settling.since,
                        });
                        return settling.level;
                    }
                }
            }
        }
    }

    fn settle_at(&mut self, level: PinState, since: Instant) {
        self.settling = Some(Settling {
            level,
            since,
            ends: Instant::now() + self.debounce_time,
        });
    }

    fn level(&mut self) -> PinState {
        let Ok(high) = self.input.is_high();
        high.into()
    }

    async fn wait_for_level(&mut self, level: PinState) {
        let Ok(()) = match level {
            PinState::High => self.input.wait_for_high().await,
            PinState::Low => self.input.wait_for_low().await,
        };
    }
}
