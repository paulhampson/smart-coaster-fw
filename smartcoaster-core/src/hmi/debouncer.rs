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
use core::future::pending;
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
    /// The last level that lasted for the debounce time. `None` until the pin has settled for the first time.
    settled: Option<PinState>,
    /// `None` until the first wait
    current: Option<Current>,
}

/// When a pin moved to a level, before any bounces. The two times differ if it is not clear whether it only bounced.
#[derive(Clone, Copy)]
pub struct Moved {
    pub earliest: Instant,
    pub latest: Instant,
}

impl Moved {
    fn at(time: Instant) -> Self {
        Self {
            earliest: time,
            latest: time,
        }
    }
}

/// The level that the pin has now, settled or not.
#[derive(Clone, Copy)]
struct Current {
    level: PinState,
    /// When the pin last changed, bounces included
    changed: Instant,
    /// When the pin moved to this level
    since: Moved,
    /// When the pin moved to the other level
    other_since: Moved,
    settling: bool,
}

/// A level that has lasted for the debounce time.
#[derive(Clone, Copy)]
pub struct Settled {
    pub level: PinState,
    /// When the pin last moved to this level
    pub since: Moved,
    /// When the pin moved away again, if it is now at the other level. It may be a spike.
    pub left: Option<Moved>,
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
            current: None,
        }
    }

    pub fn settled(&self) -> Option<Settled> {
        let (level, current) = (self.settled?, self.current?);
        let (since, left) = match level == current.level {
            true => (current.since, None),
            false => (current.other_since, Some(current.since)),
        };
        Some(Settled { level, since, left })
    }

    /// Waits for the pin to settle at a new level. The first call gives the level that the pin starts at.
    ///
    /// Nothing is lost if this is cancelled and called again.
    pub async fn wait_for_change(&mut self) -> PinState {
        let before = self.settled;
        loop {
            let level = self.wait_until_settled().await;
            if before != Some(level) {
                return level;
            }
        }
    }

    /// Waits for the pin to move and settle. It may settle at the level that it had before.
    ///
    /// Nothing is lost if this is cancelled and called again.
    pub async fn wait_until_settled(&mut self) -> PinState {
        loop {
            let Some(current) = self.current else {
                let now = Instant::now();
                self.current = Some(Current {
                    level: self.level(),
                    changed: now,
                    since: Moved::at(now),
                    other_since: Moved::at(now),
                    settling: true,
                });
                continue;
            };

            let settles = async {
                match current.settling {
                    true => Timer::at(current.changed + self.debounce_time).await,
                    false => pending().await,
                }
            };
            match select(wait_for_level(&mut self.input, !current.level), settles).await {
                Either::First(()) => self.current = Some(self.changed_from(current)),
                Either::Second(()) => {
                    self.current = Some(Current {
                        settling: false,
                        ..current
                    });
                    self.settled = Some(current.level);
                    return current.level;
                }
            }
        }
    }

    /// The pin has just moved to the other level. How long it was at the last one shows whether it was really there:
    ///
    /// - up to a quarter of the debounce time: no, that was a bounce or a spike. It moved to the other level before that.
    /// - from three quarters of it: yes, so this is a new move.
    /// - between the two: it is not clear.
    fn changed_from(&self, last: Current) -> Current {
        let now = Instant::now();
        let stayed = now - last.changed;
        let since = if stayed <= self.debounce_time / 4 {
            last.other_since
        } else if stayed >= self.debounce_time * 3 / 4 {
            Moved::at(now)
        } else {
            Moved {
                earliest: last.other_since.earliest,
                latest: now,
            }
        };
        Current {
            level: !last.level,
            changed: now,
            since,
            other_since: last.since,
            settling: true,
        }
    }

    fn level(&mut self) -> PinState {
        let Ok(high) = self.input.is_high();
        high.into()
    }
}

async fn wait_for_level(input: &mut impl Wait<Error = Infallible>, level: PinState) {
    let Ok(()) = match level {
        PinState::High => input.wait_for_high().await,
        PinState::Low => input.wait_for_low().await,
    };
}
