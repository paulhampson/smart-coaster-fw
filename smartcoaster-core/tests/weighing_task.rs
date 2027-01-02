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

//! CT-WGH: the weighing task with the real scale and driver, and a fake HX711 chip. WGH-01, WGH-03, WGH-05.
//!
//! Each test has its own channels.

mod common;

use common::hx711::{CONVERSION, Chip, Fault, hold_up_processor};
use common::{MemorySettings, leak, run, run_in_steps, wait_ms};
use core::future::pending;
use embassy_futures::join::join;
use embassy_futures::select::{Either, select};
use embassy_sync::pubsub::{PubSubChannel, WaitResult};
use embassy_time::{Duration, Instant, Timer, with_timeout};
use smartcoaster_core::application::weighing_manager::WeighingManager;
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_core::weight::WeighingSystem;
use smartcoaster_core::weight::interface::AsyncStrainGaugeInterface;
use smartcoaster_core::weight::interface::hx711async::{Hx711Async, Hx711Gain};
use smartcoaster_core::weight::messaging::{
    WeighingError, WeighingSystemOverChannel, WeightChannel, WeightChannelSubscriber,
    WeightEvents as Event, WeightRequest as Request, WeightRequestChannel,
};
use smartcoaster_core::weight::weight::WeightScale;
use smartcoaster_test_macros::req;
use std::rc::Rc;

/// Counts with nothing on the coaster, and with 500 g
const EMPTY: i32 = 8_000;
const WITH_500_G: i32 = 108_000;

/// Enough for the scale to keep all but the 3 lowest bits
const NOISE: i32 = 12;

/// Readings are taken every 250 ms. After this much longer, one has ended and the next has not begun, so a fault does not
/// start or end part-way through one.
const BETWEEN_READINGS_MS: u64 = 100;

/// The first regular reading is 250 ms after the start
const BEFORE_FIRST_READING: Duration = Duration::from_millis(200);

fn calibrated() -> MemorySettings {
    MemorySettings::with(&[
        (
            SettingsAccessorId::WeighingSystemTareOffset,
            SettingValue::Float(1000.0),
        ),
        (
            SettingsAccessorId::WeighingSystemCalibrationGradient,
            SettingValue::Float(0.04),
        ),
        (
            SettingsAccessorId::WeighingSystemBitsToDiscard,
            SettingValue::SmallUInt(3),
        ),
    ])
}

/// Runs the weighing task until the script ends. The script gets what other tasks use to ask for a weight, and
/// everything the task sends.
fn with_scale(
    chip: &Rc<Chip>,
    settings: &MemorySettings,
    script: impl AsyncFnOnce(WeighingSystemOverChannel, WeightChannelSubscriber<'static>),
) {
    let requests: &WeightRequestChannel = leak(PubSubChannel::new());
    let events: &WeightChannel = leak(PubSubChannel::new());
    let user =
        WeighingSystemOverChannel::new(events.subscriber().unwrap(), requests.publisher().unwrap());
    let (clock, data) = chip.lines();
    let driver = Hx711Async::new(clock, data, Hx711Gain::Gain128);
    // Short enough to clock out a reading in 1 ms
    run_in_steps(Duration::from_micros(20), async {
        let scale = WeightScale::new(driver, settings).await.unwrap();
        let mut task = WeighingManager::new(
            requests.subscriber().unwrap(),
            events.publisher().unwrap(),
            scale,
        );
        let script = script(user, events.subscriber().unwrap());
        select(task.run(), script).await;
    });
}

/// What has been sent since the last time this was called. No more than 10 are kept, so call it at least every 2 s.
fn sent(events: &mut WeightChannelSubscriber) -> Vec<Event> {
    let next = || match events.try_next_message()? {
        WaitResult::Message(event) => Some(event),
        WaitResult::Lagged(count) => panic!("{count} events were lost"),
    };
    core::iter::from_fn(next).collect()
}

#[track_caller]
fn assert_weights(events: &[Event], expected: f32) {
    assert!(!events.is_empty());
    for event in events {
        let Event::WeightUpdate(weight) = event else {
            panic!("{event:?}")
        };
        assert!((weight - expected).abs() < 0.2, "{weight} g");
    }
}

#[test]
#[req("WGH-01")]
fn weight_is_sent_at_least_four_times_a_second() {
    let chip = Chip::new(WITH_500_G, NOISE);
    with_scale(&chip, &calibrated(), async |_, mut events| {
        wait_ms(500).await;
        sent(&mut events);
        for _ in 0..5 {
            wait_ms(1000).await;
            let sent = sent(&mut events);
            assert!((4..=5).contains(&sent.len()), "{sent:?}");
            assert_weights(&sent, 500.0);
        }
    });
}

#[test]
#[req("WGH-01", "WGH-03")]
fn scale_is_calibrated_on_request() {
    let chip = Chip::new(EMPTY, NOISE);
    let settings = MemorySettings::default();
    with_scale(&chip, &settings, async |mut user, mut events| {
        user.stabilize_measurements().await.unwrap();
        user.tare().await.unwrap();
        chip.load.set(WITH_500_G);
        user.calibrate(500.0).await.unwrap();

        // Each reply names its request, in order. There may be weights between them
        let mut replies = sent(&mut events);
        replies.retain(|event| !matches!(event, Event::WeightUpdate(_)));
        assert_eq!(
            replies,
            [
                Request::Stabilisation,
                Request::Tare,
                Request::CalibrationAtMass(500.0)
            ]
            .map(Event::RequestCompleted)
        );

        for (counts, grams) in [
            (WITH_500_G, 500.0),
            ((EMPTY + WITH_500_G) / 2, 250.0),
            (EMPTY, 0.0),
        ] {
            chip.load.set(counts);
            wait_ms(500).await;
            sent(&mut events);
            wait_ms(1000).await;
            assert_weights(&sent(&mut events), grams);
        }
    });
    assert_eq!(
        settings.value(SettingsAccessorId::WeighingSystemBitsToDiscard),
        Some(SettingValue::SmallUInt(3))
    );
}

#[test]
#[req("WGH-01")]
fn weight_can_be_asked_for() {
    let chip = Chip::new(WITH_500_G, NOISE);
    with_scale(&chip, &calibrated(), async |mut user, _| {
        // Before the first regular reading, which could be taken for the reply
        let weight = user.get_instantaneous_weight_grams();
        let weight = with_timeout(BEFORE_FIRST_READING, weight);
        let weight = weight.await.expect("no answer").unwrap();
        assert!((weight - 500.0).abs() < 0.2, "{weight} g");
    });
}

#[test]
#[req("WGH-05")]
fn failure_of_each_request_is_reported() {
    for (request, error) in [
        (Request::Stabilisation, WeighingError::StabilisationFailed),
        (Request::Tare, WeighingError::TareFailed),
        (
            Request::CalibrationAtMass(500.0),
            WeighingError::CalibrationFailed,
        ),
        (Request::Weight, WeighingError::MeasurementFailed),
    ] {
        let chip = Chip::new(EMPTY, NOISE);
        chip.fault.set(Some(Fault::PinError));
        with_scale(&chip, &calibrated(), async |mut user, _| {
            let result = async {
                match request {
                    Request::Stabilisation => user.stabilize_measurements().await,
                    Request::Tare => user.tare().await,
                    Request::CalibrationAtMass(mass) => user.calibrate(mass).await,
                    Request::Weight => user.get_instantaneous_weight_grams().await.map(|_| ()),
                }
            };
            // Before the first regular reading, which fails too, and could be taken for the reply
            let result = with_timeout(BEFORE_FIRST_READING, result).await;
            let result = result.unwrap_or_else(|_| panic!("no reply to {request:?}"));
            assert_eq!(result, Err(error));
        });
    }
}

#[test]
#[req("WGH-05")]
fn weighing_carries_on_after_errors() {
    let chip = Chip::new(WITH_500_G, NOISE);
    with_scale(&chip, &calibrated(), async |_, mut events| {
        wait_ms(BETWEEN_READINGS_MS).await;
        for _ in 0..2 {
            wait_ms(500).await;
            sent(&mut events);
            wait_ms(1000).await;
            assert_weights(&sent(&mut events), 500.0);

            chip.fault.set(Some(Fault::PinError));
            wait_ms(1000).await;
            let error = Event::RequestFailed(WeighingError::MeasurementFailed);
            let sent = sent(&mut events);
            assert!((4..=5).contains(&sent.len()), "{sent:?}");
            assert!(sent.iter().all(|event| *event == error), "{sent:?}");
            chip.fault.set(None);
        }
    });
}

#[test]
#[req("WGH-05")]
fn scale_that_stops_answering_is_an_error() {
    let chip = Chip::new(WITH_500_G, NOISE);
    with_scale(&chip, &calibrated(), async |_, mut events| {
        wait_ms(1000 + BETWEEN_READINGS_MS).await;
        assert_weights(&sent(&mut events), 500.0);

        chip.fault.set(Some(Fault::Silent));
        let mut failed = false;
        for _ in 0..5 {
            wait_ms(1000).await;
            let error = Event::RequestFailed(WeighingError::MeasurementFailed);
            failed |= sent(&mut events).contains(&error);
        }
        assert!(failed, "no error in 5 s");
    });
}

#[test]
#[req("WGH-05")]
fn data_line_that_is_stuck_low_is_an_error() {
    let chip = Chip::new(WITH_500_G, NOISE);
    with_scale(&chip, &calibrated(), async |_, mut events| {
        wait_ms(1000 + BETWEEN_READINGS_MS).await;
        assert_weights(&sent(&mut events), 500.0);

        chip.fault.set(Some(Fault::StuckLow));
        wait_ms(1500).await;
        let error = Event::RequestFailed(WeighingError::MeasurementFailed);
        let sent = sent(&mut events);
        assert!(sent.contains(&error), "{sent:?}");
    });
}

#[test]
#[req("WGH-05")]
fn old_error_does_not_fail_a_new_request() {
    let chip = Chip::new(EMPTY, NOISE);
    with_scale(&chip, &calibrated(), async |mut user, mut events| {
        chip.fault.set(Some(Fault::PinError));
        wait_ms(1000 + BETWEEN_READINGS_MS).await;
        chip.fault.set(None);
        sent(&mut events);
        wait_ms(1000).await;
        assert_weights(&sent(&mut events), 0.0);

        let result = user.tare().await;
        assert_eq!(result, Ok(()), "failed because of an old error");
    });
}

#[test]
#[req("WGH-05")]
fn each_request_fails_if_the_scale_does_not_answer() {
    let chip = Chip::new(EMPTY, NOISE);
    chip.fault.set(Some(Fault::Silent));
    with_scale(&chip, &calibrated(), async |mut user, _| {
        // A regular reading may have to fail first
        const LIMIT: Duration = Duration::from_millis(2500);
        for (step, error) in [
            ("stabilise", WeighingError::StabilisationFailed),
            ("tare", WeighingError::TareFailed),
            ("calibrate", WeighingError::CalibrationFailed),
        ] {
            let result = async {
                match step {
                    "stabilise" => user.stabilize_measurements().await,
                    "tare" => user.tare().await,
                    _ => user.calibrate(500.0).await,
                }
            };
            assert_eq!(with_timeout(LIMIT, result).await, Ok(Err(error)), "{step}");
        }
    });
}

#[test]
#[req("WGH-05")]
fn slow_answer_is_not_an_error() {
    let chip = Chip::new(WITH_500_G, NOISE);
    with_scale(&chip, &calibrated(), async |_, mut events| {
        wait_ms(1000 + BETWEEN_READINGS_MS).await;
        sent(&mut events);
        // The next reading begins 150 ms from now, and then waits for 800 ms. That is as long as a reset of the chip and a
        // flash erase take together
        chip.fault.set(Some(Fault::Silent));
        wait_ms(150 + 800).await;
        chip.fault.set(None);
        wait_ms(1000).await;
        assert_weights(&sent(&mut events), 500.0);
    });
}

#[test]
#[req("WGH-01", "WGH-05")]
fn scale_that_answers_again_is_read_at_the_usual_rate() {
    let chip = Chip::new(WITH_500_G, NOISE);
    with_scale(&chip, &calibrated(), async |_, mut events| {
        chip.fault.set(Some(Fault::Silent));
        wait_ms(6000).await;
        chip.fault.set(None);
        // The last failure may still have to be sent
        wait_ms(500).await;
        while events.try_next_message().is_some() {}
        for _ in 0..3 {
            wait_ms(1000).await;
            let sent = sent(&mut events);
            assert!((4..=5).contains(&sent.len()), "{sent:?}");
            assert_weights(&sent, 500.0);
        }
    });
}

#[test]
#[req("WGH-05")]
fn error_of_a_regular_reading_does_not_fail_a_request() {
    let chip = Chip::new(EMPTY, NOISE);
    with_scale(&chip, &calibrated(), async |mut user, mut events| {
        // The first reading begins after 250 ms, and fails after the request has been sent
        chip.fault.set(Some(Fault::Silent));
        wait_ms(500).await;
        let answers_again = async {
            wait_ms(1000).await;
            chip.fault.set(None);
        };
        let (result, ()) = join(user.tare(), answers_again).await;
        let error = Event::RequestFailed(WeighingError::MeasurementFailed);
        assert_eq!(sent(&mut events).first(), Some(&error));
        assert_eq!(result, Ok(()), "failed because of a regular reading");
    });
}

/// Like the empty scale of the test coaster
const RAW: i32 = -384_874;

/// When the processor is held up
#[derive(Clone, Copy, Debug)]
enum HoldUp {
    Never,
    /// From this long after the chip was started
    From(Duration, Duration),
    /// After this many clock pulses
    AfterPulse(usize, Duration),
}

/// One raw reading that begins this long after the chip was started
fn raw_reading(begin: Duration, hold_up: HoldUp) -> i32 {
    run(async {
        let chip = Chip::new(RAW, 0);
        let (clock, data) = chip.lines();
        let mut driver = Hx711Async::new(clock, data, Hx711Gain::Gain128);
        let started = Instant::now();
        if let HoldUp::AfterPulse(pulses, time) = hold_up {
            chip.hold_up.set(Some((pulses, time)));
        }
        let other_task = async {
            if let HoldUp::From(from, time) = hold_up {
                Timer::at(started + from).await;
                hold_up_processor(time);
            }
            pending().await
        };
        let reading = async {
            driver.initialize().await.unwrap();
            Timer::at(started + begin).await;
            driver.get_next_reading().await.unwrap()
        };
        match select(reading, other_task).await {
            Either::First(reading) => reading,
            Either::Second(never) => never,
        }
    })
}

#[test]
#[req("WGH-01")]
fn reading_is_right_whenever_it_begins() {
    let update = 2 * CONVERSION.as_micros();
    let near_the_update = (update - 400..update + 200).step_by(5);
    let anywhere = (0..update).step_by(7_001);
    for begin in near_the_update.chain(anywhere) {
        let reading = raw_reading(Duration::from_micros(begin), HoldUp::Never);
        let before = update as i64 - begin as i64;
        assert_eq!(reading, RAW, "began {before} us before an update ended");
    }
}

/// The reading begins 15 ms before the first result is ready, so the driver has waited for a while when that comes.
#[test]
#[req("WGH-01")]
fn reading_is_right_however_long_the_processor_is_held_up() {
    let conversion = CONVERSION.as_micros();
    let begin = Duration::from_micros(conversion - 15_000);
    let mut hold_ups = Vec::new();

    // From just before the result is ready, or longer before it, until near the end of the next update or any other time
    let near_the_update = (2 * conversion - 400..2 * conversion + 200).step_by(10);
    let anywhere = (conversion..3 * conversion).step_by(7_001);
    for until in near_the_update.chain(anywhere) {
        for before in [1, 4_000, 14_000] {
            let from = conversion - before;
            let time = Duration::from_micros(until - from);
            hold_ups.push(HoldUp::From(Duration::from_micros(from), time));
        }
    }

    // During the reading
    let near_the_update = (conversion - 400..conversion + 200).step_by(10);
    let anywhere = (0..2 * conversion).step_by(7_001);
    for time in near_the_update.chain(anywhere) {
        for pulses in [1, 12, 24] {
            hold_ups.push(HoldUp::AfterPulse(pulses, Duration::from_micros(time)));
        }
    }

    let is_wrong = |hold_up: &HoldUp| raw_reading(begin, *hold_up) != RAW;
    let wrong: Vec<_> = hold_ups.into_iter().filter(is_wrong).collect();
    assert!(wrong.is_empty(), "false readings: {wrong:?}");
}
