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

//! Where the test image joins in: the versions of the functions in `hooks.rs` that let the commands see and change things.

use super::{CLOCK_FAULT, LEDS, READINGS, WEIGHT_CONTROL, usb};
use crate::LED_COUNT;
use embassy_time::{Duration, block_for};
use smartcoaster_core::test_cli::{RecordedLeds, TestClock, TestGauge, TimedClock};

pub fn gauge<G>(gauge: G) -> TestGauge<G> {
    TestGauge {
        gauge,
        control: &WEIGHT_CONTROL,
        log: &READINGS,
    }
}

pub fn gauge_clock<P>(pin: P) -> TimedClock<P> {
    TimedClock::new(pin, &READINGS)
}

pub fn clock<C>(clock: C) -> TestClock<C> {
    TestClock {
        clock,
        fault: &CLOCK_FAULT,
    }
}

pub fn leds<L>(leds: L) -> RecordedLeds<L, LED_COUNT> {
    RecordedLeds {
        leds,
        mirror: &LEDS,
    }
}

/// Takes the coaster off the USB bus, as the `reset` command does. The computer then sees the bootloader as another device.
pub fn before_reset() {
    usb::detach();
    block_for(Duration::from_millis(50));
}

pub mod task {
    use smartcoaster_core::test_cli::TaskWatch;

    macro_rules! tasks {
        ($($name:ident = $text:literal),* $(,)?) => {
            pub static ALL: &[&TaskWatch] = &[$(&watches::$name),*];

            #[allow(non_upper_case_globals)]
            mod watches {
                use super::TaskWatch;
                $(pub static $name: TaskWatch = TaskWatch::new($text);)*
            }

            $(pub fn $name<T>(task: impl Future<Output = T>) -> impl Future<Output = T> {
                watches::$name.watch(task)
            })*
        };
    }

    // The same names as in the simulated coaster
    tasks!(
        input = "input",
        led = "led",
        weighing = "weighing",
        clock = "clock",
        storage = "storage",
        display = "display",
        application = "application",
        drink_monitor = "drink-monitor",
    );
}
