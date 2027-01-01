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

//! Where the test image joins in. In a release, each of these gives back what it was given.

pub fn gauge<G>(gauge: G) -> G {
    gauge
}

pub fn gauge_clock<P>(pin: P) -> P {
    pin
}

pub fn clock<C>(clock: C) -> C {
    clock
}

pub fn leds<L>(leds: L) -> L {
    leds
}

/// Called just before the coaster restarts itself.
pub fn before_reset() {}

macro_rules! tasks {
    ($($name:ident),*) => {
        $(pub fn $name<T>(task: impl Future<Output = T>) -> impl Future<Output = T> {
            task
        })*
    };
}

pub mod task {
    tasks!(
        input,
        led,
        weighing,
        clock,
        storage,
        display,
        application,
        drink_monitor
    );
}
