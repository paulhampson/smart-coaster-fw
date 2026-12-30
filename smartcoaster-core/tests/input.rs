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
use embassy_futures::select::select;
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

/// Runs the input task while `script` works the controls. Returns the messages sent.
fn messages(script: impl AsyncFnOnce(&Controls)) -> Vec<HmiMessage> {
    let controls = Controls {
        button: Pin::new(),
        dt: Pin::new(),
        clk: Pin::new(),
    };
    let channel: HmiChannel = PubSubChannel::new();
    let mut subscriber = channel.subscriber().unwrap();
    let button = Debouncer::new(controls.button.clone(), DEBOUNCE);
    let mut encoder =
        DebouncedRotaryEncoder::new(controls.dt.clone(), controls.clk.clone(), DEBOUNCE);

    run_slowly(select(
        hmi_input_handler(channel.publisher().unwrap(), button, &mut encoder),
        async {
            wait_ms(SETTLED_MS).await;
            script(&controls).await;
            wait_ms(SETTLED_MS).await;
        },
    ));
    core::iter::from_fn(|| subscriber.try_next_message_pure()).collect()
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
