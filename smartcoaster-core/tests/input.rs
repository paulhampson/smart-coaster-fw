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

//! CT-HMI, in part: the button and encoder on fake pins, up to the messages they send. SET-01.

mod common;

use common::{run_slowly, wait_ms};
use core::convert::Infallible;
use core::future::poll_fn;
use core::task::Poll;
use embassy_futures::select::select3;
use embassy_sync::pubsub::PubSubChannel;
use embassy_time::Duration;
use embedded_hal::digital::{ErrorType, InputPin};
use embedded_hal_async::digital::Wait;
use smartcoaster_core::hmi::debounced_rotary_encoder::DebouncedRotaryEncoder;
use smartcoaster_core::hmi::debouncer::Debouncer;
use smartcoaster_core::hmi::inputs::hmi_input_handler;
use smartcoaster_core::hmi::messaging::{HmiChannel, HmiMessage};
use smartcoaster_core::hmi::rotary_encoder::Direction;
use smartcoaster_test_macros::req;
use std::cell::Cell;
use std::rc::Rc;

const DEBOUNCE: Duration = Duration::from_millis(4);

/// Longer than the input code needs to settle and listen again
const SETTLED_MS: u64 = 20;

/// A pin with a pull-up. A clone is another handle to the same pin. It counts edges, as the interrupt hardware does, so
/// that a wait cannot miss one.
#[derive(Clone)]
struct Pin(Rc<PinState>);

struct PinState {
    high: Cell<bool>,
    rises: Cell<usize>,
    falls: Cell<usize>,
}

impl Pin {
    fn new() -> Self {
        Self(Rc::new(PinState {
            high: Cell::new(true),
            rises: Cell::new(0),
            falls: Cell::new(0),
        }))
    }

    fn set(&self, high: bool) {
        if self.0.high.replace(high) != high {
            let edges = if high { &self.0.rises } else { &self.0.falls };
            edges.set(edges.get() + 1);
        }
    }

    async fn until(&self, done: impl Fn(&PinState) -> bool) -> Result<(), Infallible> {
        poll_fn(|_| match done(&self.0) {
            true => Poll::Ready(Ok(())),
            false => Poll::Pending,
        })
        .await
    }
}

impl ErrorType for Pin {
    type Error = Infallible;
}

impl InputPin for Pin {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        Ok(self.0.high.get())
    }

    fn is_low(&mut self) -> Result<bool, Infallible> {
        Ok(!self.0.high.get())
    }
}

impl Wait for Pin {
    async fn wait_for_high(&mut self) -> Result<(), Infallible> {
        self.until(|pin| pin.high.get()).await
    }

    async fn wait_for_low(&mut self) -> Result<(), Infallible> {
        self.until(|pin| !pin.high.get()).await
    }

    async fn wait_for_rising_edge(&mut self) -> Result<(), Infallible> {
        let rises = self.0.rises.get();
        self.until(|pin| pin.rises.get() != rises).await
    }

    async fn wait_for_falling_edge(&mut self) -> Result<(), Infallible> {
        let falls = self.0.falls.get();
        self.until(|pin| pin.falls.get() != falls).await
    }

    async fn wait_for_any_edge(&mut self) -> Result<(), Infallible> {
        let edges = self.0.rises.get() + self.0.falls.get();
        self.until(|pin| pin.rises.get() + pin.falls.get() != edges)
            .await
    }
}

struct Controls {
    button: Pin,
    dt: Pin,
    clk: Pin,
}

impl Controls {
    fn new() -> Self {
        Self {
            button: Pin::new(),
            dt: Pin::new(),
            clk: Pin::new(),
        }
    }
}

/// Runs the input task while `script` works the controls. Returns the messages sent.
fn messages(script: impl AsyncFnOnce(&Controls)) -> Vec<HmiMessage> {
    messages_from(Controls::new(), script)
}

/// Like `messages`, with the controls as they are when the coaster starts.
fn messages_from(controls: Controls, script: impl AsyncFnOnce(&Controls)) -> Vec<HmiMessage> {
    let channel: HmiChannel = PubSubChannel::new();
    let mut subscriber = channel.subscriber().unwrap();
    let button = Debouncer::new(controls.button.clone(), DEBOUNCE);
    let mut encoder =
        DebouncedRotaryEncoder::new(controls.dt.clone(), controls.clk.clone(), DEBOUNCE);

    let mut sent = Vec::new();
    let receiver = async {
        loop {
            sent.push(subscriber.next_message_pure().await);
        }
    };
    run_slowly(select3(
        receiver,
        hmi_input_handler(channel.publisher().unwrap(), button, &mut encoder),
        async {
            wait_ms(SETTLED_MS).await;
            script(&controls).await;
            wait_ms(SETTLED_MS).await;
        },
    ));
    sent
}

#[test]
#[req("SET-01")]
fn press_and_release_are_sent_once_each() {
    let sent = messages(async |controls| {
        for _ in 0..2 {
            controls.button.set(false);
            wait_ms(SETTLED_MS).await;
            controls.button.set(true);
            wait_ms(SETTLED_MS).await;
        }
    });
    let click = [
        HmiMessage::PushButtonPressed(true),
        HmiMessage::PushButtonPressed(false),
    ];
    assert_eq!(sent, [click, click].concat());
}

#[test]
#[req("SET-01")]
fn bouncing_press_is_sent_once() {
    let sent = messages(async |controls| {
        for high in [false, true, false, true, false] {
            controls.button.set(high);
            wait_ms(2).await;
        }
    });
    assert_eq!(sent, [HmiMessage::PushButtonPressed(true)]);
}

#[test]
#[req("SET-01")]
fn press_shorter_than_the_debounce_time_is_ignored() {
    let sent = messages(async |controls| {
        controls.button.set(false);
        wait_ms(2).await;
        controls.button.set(true);
    });
    assert_eq!(sent, []);
}

#[test]
#[req("SET-01")]
fn press_is_sent_only_after_the_debounce_time() {
    let sent = messages(async |controls| {
        controls.button.set(false);
        wait_ms(2).await;
        controls.button.set(true);
        wait_ms(3).await;
        controls.button.set(false);
        wait_ms(2).await;
        controls.button.set(true);
    });
    assert_eq!(sent, []);
}

/// One step of the encoder: both lines change, `first` before `second`.
async fn turn(first: &Pin, second: &Pin, high: bool) {
    first.set(high);
    wait_ms(6).await;
    second.set(high);
    wait_ms(SETTLED_MS).await;
}

#[test]
#[req("SET-01")]
fn encoder_direction_comes_from_the_line_that_changes_first() {
    // Two steps each way, so each direction starts once with both lines high and once with both low
    let sent = messages(async |controls| {
        turn(&controls.clk, &controls.dt, false).await;
        turn(&controls.clk, &controls.dt, true).await;
        turn(&controls.dt, &controls.clk, false).await;
        turn(&controls.dt, &controls.clk, true).await;
    });
    assert_eq!(
        sent,
        [
            HmiMessage::EncoderUpdate(Direction::Clockwise),
            HmiMessage::EncoderUpdate(Direction::Clockwise),
            HmiMessage::EncoderUpdate(Direction::CounterClockwise),
            HmiMessage::EncoderUpdate(Direction::CounterClockwise),
        ]
    );
}

#[test]
#[req("SET-01")]
fn long_press_is_one_press_and_one_release() {
    let sent = messages(async |controls| {
        controls.button.set(false);
        wait_ms(2500).await;
        controls.button.set(true);
    });
    assert_eq!(sent, [true, false].map(HmiMessage::PushButtonPressed));

    let held = messages(async |controls| {
        controls.button.set(false);
        wait_ms(2500).await;
    });
    assert_eq!(held, [HmiMessage::PushButtonPressed(true)]);
}

#[test]
#[req("SET-01")]
fn bouncing_step_is_sent_once() {
    let sent = messages(async |controls| {
        for (first, second) in [(&controls.clk, &controls.dt), (&controls.dt, &controls.clk)] {
            for level in [false, true] {
                for line in [first, second] {
                    for high in [level, !level, level, !level, level] {
                        line.set(high);
                        wait_ms(1).await;
                    }
                    wait_ms(5).await;
                }
                wait_ms(SETTLED_MS).await;
            }
        }
    });
    let expected = [
        Direction::Clockwise,
        Direction::Clockwise,
        Direction::CounterClockwise,
        Direction::CounterClockwise,
    ];
    assert_eq!(sent, expected.map(HmiMessage::EncoderUpdate));
}

/// Turns 50 steps each way without a rest. Each step lasts `step_ms`, and its second line changes `lead_ms` after the first.
fn check_every_step_counts(step_ms: u64, lead_ms: u64) {
    const STEPS: usize = 50;
    for direction in [Direction::Clockwise, Direction::CounterClockwise] {
        let sent = messages(async |controls| {
            let (first, second) = match direction {
                Direction::Clockwise => (&controls.clk, &controls.dt),
                _ => (&controls.dt, &controls.clk),
            };
            for step in 0..STEPS {
                first.set(step % 2 == 1);
                wait_ms(lead_ms).await;
                second.set(step % 2 == 1);
                wait_ms(step_ms - lead_ms).await;
            }
        });
        assert_eq!(sent, [HmiMessage::EncoderUpdate(direction); STEPS]);
    }
}

#[test]
#[req("SET-01")]
fn every_step_counts_at_100_steps_a_second() {
    check_every_step_counts(10, 5);
}

#[test]
#[req("SET-01")]
fn every_step_counts_at_200_steps_a_second() {
    check_every_step_counts(5, 2);
}

#[test]
#[req("SET-01")]
fn button_works_between_steps() {
    let sent = messages(async |controls| {
        turn(&controls.clk, &controls.dt, false).await;
        controls.button.set(false);
        wait_ms(SETTLED_MS).await;
        turn(&controls.clk, &controls.dt, true).await;
        controls.button.set(true);
        wait_ms(SETTLED_MS).await;
    });
    let step = HmiMessage::EncoderUpdate(Direction::Clockwise);
    let [press, release] = [true, false].map(HmiMessage::PushButtonPressed);
    assert_eq!(sent, [step, press, step, release]);
}

/// Clicks the button, and turns one step that starts this long after the press or after the release. Gives the button
/// messages, and the number of steps sent.
fn click_with_a_step(step_after_press: bool, delay_ms: u64) -> (Vec<HmiMessage>, usize) {
    let mut sent = messages(async |controls| {
        for pressed in [true, false] {
            controls.button.set(!pressed);
            if pressed == step_after_press {
                wait_ms(delay_ms).await;
                turn(&controls.clk, &controls.dt, false).await;
            }
            wait_ms(SETTLED_MS).await;
        }
    });
    let count = sent.len();
    sent.retain(|message| matches!(message, HmiMessage::PushButtonPressed(_)));
    let steps = count - sent.len();
    (sent, steps)
}

/// The step may start before the button has settled, or just after
const STEP_DELAYS_MS: core::ops::RangeInclusive<u64> = 0..=10;

#[test]
#[req("SET-01")]
fn step_just_after_a_press_loses_nothing() {
    let click = [true, false].map(HmiMessage::PushButtonPressed).to_vec();
    for delay in STEP_DELAYS_MS {
        assert_eq!(
            click_with_a_step(true, delay),
            (click.clone(), 1),
            "step {delay} ms after the press"
        );
    }
}

#[test]
#[req("SET-01")]
fn step_just_after_a_release_loses_nothing() {
    let click = [true, false].map(HmiMessage::PushButtonPressed).to_vec();
    for delay in STEP_DELAYS_MS {
        assert_eq!(
            click_with_a_step(false, delay),
            (click.clone(), 1),
            "step {delay} ms after the release"
        );
    }
}

#[test]
#[req("SET-01")]
fn spike_on_an_encoder_line_is_ignored() {
    let sent = messages(async |controls| {
        controls.clk.set(false);
        wait_ms(1).await;
        controls.clk.set(true);
    });
    assert_eq!(sent, [], "a spike of 1 ms was taken as a step");
}

#[test]
#[req("SET-01")]
fn part_of_a_step_and_back_is_ignored() {
    let sent = messages(async |controls| {
        controls.clk.set(false);
        wait_ms(50).await;
        controls.clk.set(true);
    });
    assert_eq!(sent, [], "part of a step was taken as a step");
}

#[test]
#[req("SET-01")]
fn spike_on_the_second_line_during_a_step_is_ignored() {
    let sent = messages(async |controls| {
        controls.clk.set(false);
        wait_ms(SETTLED_MS).await;
        controls.dt.set(false);
        wait_ms(1).await;
        controls.dt.set(true);
        wait_ms(SETTLED_MS).await;
        controls.clk.set(true);
    });
    assert_eq!(sent, []);
}

#[test]
#[req("SET-01")]
fn direction_is_right_when_the_first_line_bounces_past_the_second() {
    for direction in [Direction::Clockwise, Direction::CounterClockwise] {
        let sent = messages(async |controls| {
            let (first, second) = match direction {
                Direction::Clockwise => (&controls.clk, &controls.dt),
                _ => (&controls.dt, &controls.clk),
            };
            for level in [false, true] {
                for (line, high) in [
                    (first, level),
                    (first, !level),
                    (second, level),
                    (first, level),
                ] {
                    line.set(high);
                    wait_ms(1).await;
                }
                wait_ms(SETTLED_MS).await;
            }
        });
        assert_eq!(sent, [HmiMessage::EncoderUpdate(direction); 2]);
    }
}

#[test]
#[req("SET-01")]
fn button_held_at_start_up_counts_only_when_pressed_again() {
    let controls = Controls::new();
    controls.button.set(false);
    let sent = messages_from(controls, async |controls| {
        controls.button.set(true);
        wait_ms(SETTLED_MS).await;
        controls.button.set(false);
    });
    assert_eq!(sent, [HmiMessage::PushButtonPressed(true)]);
}
