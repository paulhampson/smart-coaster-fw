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

use crate::hmi::debouncer::{Debouncer, Moved};
use crate::hmi::rotary_encoder::{Direction, RotaryEncoder};
use core::convert::Infallible;
use embassy_futures::select::{Either, select};
use embassy_time::Duration;
use embedded_hal::digital::{InputPin, PinState};
use embedded_hal_async::digital::Wait;

/// If the two lines are seen to move closer together than this, nothing says which one moved first. It happens when the
/// input code could not run while they moved, as in a flash write. A hand cannot turn this fast.
const ORDER_UNKNOWN: Duration = Duration::from_micros(500);

fn is_before(first: Moved, second: Moved) -> bool {
    first.latest + ORDER_UNKNOWN <= second.earliest
}

/// An encoder on which each step moves both lines to the other level.
pub struct DebouncedRotaryEncoder<P> {
    debounced_dt: Debouncer<P>,
    debounced_clk: Debouncer<P>,
    /// The level of both lines after the last whole step. `None` until both have been at the same level.
    rest: Option<PinState>,
}

impl<P> DebouncedRotaryEncoder<P>
where
    P: InputPin<Error = Infallible> + Wait,
{
    pub fn new(pin_dt: P, pin_clk: P, debounce_duration: Duration) -> Self {
        Self {
            debounced_dt: Debouncer::new(pin_dt, debounce_duration),
            debounced_clk: Debouncer::new(pin_clk, debounce_duration),
            rest: None,
        }
    }
}

impl<P> RotaryEncoder for DebouncedRotaryEncoder<P>
where
    P: InputPin<Error = Infallible> + Wait,
{
    /// Waits for a whole step. Its direction comes from the line that moved first. A step is ignored if that is not known.
    async fn state_change(&mut self) -> Direction {
        loop {
            select(
                self.debounced_dt.wait_until_settled(),
                self.debounced_clk.wait_until_settled(),
            )
            .await;

            let (Some(dt), Some(clk)) = (self.debounced_dt.settled(), self.debounced_clk.settled())
            else {
                continue;
            };
            if dt.level != clk.level || self.rest == Some(dt.level) {
                continue;
            }
            // In a quick turn, one line may have left the level before the other one came to it
            if dt
                .left
                .is_some_and(|left| left.earliest <= clk.since.latest)
                || clk
                    .left
                    .is_some_and(|left| left.earliest <= dt.since.latest)
            {
                continue;
            }
            if self.rest.replace(dt.level).is_none() {
                continue;
            }
            if is_before(clk.since, dt.since) {
                return Direction::Clockwise;
            }
            if is_before(dt.since, clk.since) {
                return Direction::CounterClockwise;
            }
        }
    }
}

#[allow(dead_code)]
pub struct RawRotaryEncoder<P> {
    dt: P,
    clk: P,
}

#[allow(dead_code)]
impl<P> RawRotaryEncoder<P>
where
    P: InputPin<Error = Infallible> + Wait,
{
    fn new(pin_dt: P, pin_clk: P) -> Self {
        Self {
            dt: pin_dt,
            clk: pin_clk,
        }
    }

    fn get_current_state(&mut self) -> u8 {
        let mut s = 0u8;
        let Ok(dt_high) = self.dt.is_high();
        let Ok(clk_high) = self.clk.is_high();
        if dt_high {
            s |= 0b01;
        }
        if clk_high {
            s |= 0b10;
        }
        s
    }
}

#[allow(dead_code)]
impl<P> RotaryEncoder for RawRotaryEncoder<P>
where
    P: InputPin<Error = Infallible> + Wait,
{
    async fn state_change(&mut self) -> Direction {
        let mut s = self.get_current_state();
        s |= s << 2;

        let io_changes = select(self.dt.wait_for_any_edge(), self.clk.wait_for_any_edge()).await;

        match io_changes {
            Either::First(_) => {
                let Ok(dt_high) = self.dt.is_high();
                if dt_high {
                    s |= 0b0100;
                    let Ok(()) = self.clk.wait_for_high().await;
                } else {
                    s &= 0b1011;
                    let Ok(()) = self.clk.wait_for_low().await;
                }
            }
            Either::Second(_) => {
                let Ok(clk_high) = self.clk.is_high();
                if clk_high {
                    s |= 0b1000;
                    let Ok(()) = self.dt.wait_for_high().await;
                } else {
                    s &= 0b0111;
                    let Ok(()) = self.dt.wait_for_low().await;
                }
            }
        }

        s.into()
    }
}
