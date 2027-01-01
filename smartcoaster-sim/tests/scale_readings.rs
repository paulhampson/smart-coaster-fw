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

//! The record of what the scale's driver gave, and the timing of its clock line. Section 4.2 of the verification plan.

use embassy_time::{Duration, MockDriver};
use embedded_hal::digital::{ErrorType, OutputPin};
use smartcoaster_core::test_cli::{
    KEPT_READINGS, ReadingLog, ScaleReading, TestGauge, TimedClock, WeightControl,
};
use smartcoaster_core::weight::interface::AsyncStrainGaugeInterface;
use smartcoaster_test_macros::req;
use std::cell::Cell;
use std::convert::Infallible;
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

fn advance(us: u64) {
    MockDriver::get().advance(Duration::from_micros(us));
}

#[derive(Clone, Default)]
struct Pin(Rc<Cell<bool>>);

impl ErrorType for Pin {
    type Error = Infallible;
}

impl OutputPin for Pin {
    fn set_low(&mut self) -> Result<(), Infallible> {
        self.0.set(false);
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), Infallible> {
        self.0.set(true);
        Ok(())
    }
}

/// Clocks once for each of these times, in microseconds, and then gives the reading.
struct Gauge<C> {
    clock: C,
    pulses: Vec<Vec<u64>>,
    readings: Vec<Result<i32, ()>>,
}

impl<C: OutputPin> AsyncStrainGaugeInterface for Gauge<C> {
    type Error = ();

    async fn initialize(&mut self) -> Result<(), ()> {
        Ok(())
    }

    async fn get_next_reading(&mut self) -> Result<i32, ()> {
        for high in self.pulses.remove(0) {
            self.clock.set_high().unwrap();
            advance(high);
            self.clock.set_low().unwrap();
            advance(500);
        }
        self.readings.remove(0)
    }

    async fn power_down(&mut self) -> Result<(), ()> {
        Ok(())
    }

    async fn power_up(&mut self) -> Result<(), ()> {
        Ok(())
    }

    fn get_adc_bit_count(&self) -> usize {
        24
    }
}

fn now<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("it waits"),
    }
}

fn all(log: &ReadingLog, mut after: u32) -> Vec<ScaleReading> {
    let next = || {
        let reading = log.next_after(after)?;
        after = reading.number;
        Some(reading)
    };
    std::iter::from_fn(next).collect()
}

/// The clock belongs to the whole program, so this is one test.
#[test]
#[req("SYS-09")]
fn the_last_readings_of_the_driver_are_kept_with_their_longest_clock_pulse() {
    let log: &'static ReadingLog = Box::leak(Box::default());
    let control: &'static WeightControl = Box::leak(Box::default());
    let pin = Pin::default();
    let clock = TimedClock::new(pin.clone(), log);
    let mut gauge = TestGauge {
        gauge: Gauge {
            clock,
            pulses: vec![vec![3, 70, 5], vec![4, 2], vec![]],
            readings: vec![Ok(-384_875), Ok(-1), Err(())],
        },
        control,
        log,
    };
    assert_eq!(all(log, 0), []);
    for _ in 0..3 {
        let _ = now(gauge.get_next_reading());
        assert!(!pin.0.get(), "the real line follows");
    }
    let readings = all(log, 0);
    let values: Vec<_> = readings
        .iter()
        .map(|r| (r.number, r.counts, r.high_us))
        .collect();
    let expected = [(1, Some(-384_875), 70), (2, Some(-1), 4), (3, None, 0)];
    assert_eq!(values, expected);
    assert_eq!(all(log, 2), readings[2..]);
    assert_eq!(all(log, 3), []);

    // A replaced weight does not hide the real one
    gauge.gauge.pulses = vec![vec![1]; 40];
    gauge.gauge.readings = vec![Ok(5); 40];
    advance(10_000);
    let start = embassy_time::Instant::now().as_millis() as u32;
    control.set_counts(Some(1_000));
    for _ in 0..40 {
        assert_eq!(now(gauge.get_next_reading()).ok(), Some(1_000));
    }
    let readings = all(log, 0);
    assert_eq!(readings.len(), KEPT_READINGS);
    assert_eq!((readings[0].number, readings[31].number), (12, 43));
    assert!(
        readings
            .iter()
            .all(|r| r.counts == Some(5) && r.ms >= start)
    );
}
