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

use common::{run_in_steps, wait_ms};
use core::convert::Infallible;
use core::future::poll_fn;
use core::task::Poll;
use embassy_futures::select::select3;
use embassy_sync::pubsub::PubSubChannel;
use embassy_time::{Duration, Timer};
use embedded_hal::digital::{ErrorType, InputPin};
use embedded_hal_async::digital::Wait;
use proptest::prelude::*;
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
    messages_polled_every(Duration::from_millis(1), controls, script)
}

/// Like `messages_from`, for a script that changes the controls at other times than whole milliseconds.
fn messages_polled_every(
    interval: Duration,
    controls: Controls,
    script: impl AsyncFnOnce(&Controls),
) -> Vec<HmiMessage> {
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
    run_in_steps(
        interval,
        select3(
            receiver,
            hmi_input_handler(channel.publisher().unwrap(), button, &mut encoder),
            async {
                wait_ms(SETTLED_MS).await;
                script(&controls).await;
                wait_ms(SETTLED_MS).await;
            },
        ),
    );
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
            let (first, second) = lines_in_order(controls, direction);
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
        let sent = bounce_past_the_second_line(direction, 2);
        assert_eq!(sent, [HmiMessage::EncoderUpdate(direction); 2]);
    }
}

/// Two steps. In each, the first line moves for 1 ms, goes back for `back` half milliseconds, then moves again. The
/// second line moves half a millisecond after the first one goes back.
fn bounce_past_the_second_line(direction: Direction, back: u64) -> Vec<HmiMessage> {
    messages_polled_every(HALF_MS, Controls::new(), async |controls| {
        let (first, second) = lines_in_order(controls, direction);
        for level in [false, true] {
            first.set(level);
            wait_ms(1).await;
            first.set(!level);
            Timer::after(HALF_MS).await;
            second.set(level);
            Timer::after(HALF_MS * (back as u32 - 1)).await;
            first.set(level);
            wait_ms(SETTLED_MS).await;
        }
    })
}

/// Nothing tells these apart from a spike on the first line, followed by a step the other way.
#[test]
#[req("SET-01")]
fn step_is_ignored_when_a_long_bounce_hides_its_direction() {
    for direction in [Direction::Clockwise, Direction::CounterClockwise] {
        for back in 3..=5 {
            let sent = bounce_past_the_second_line(direction, back);
            assert_eq!(sent, [], "back for {back} half milliseconds");
        }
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

const HALF_MS: Duration = Duration::from_micros(500);

/// In half milliseconds, at 200 steps a second
const QUICK_STEP: usize = 10;

/// The first and second line of a step in this direction.
fn lines_in_order(controls: &Controls, direction: Direction) -> (&Pin, &Pin) {
    match direction {
        Direction::Clockwise => (&controls.clk, &controls.dt),
        _ => (&controls.dt, &controls.clk),
    }
}

/// The level of a line that changes once in each quick step. After each change it touches the new level for half a
/// millisecond, then goes back for the time in `bounces`. Times are in half milliseconds.
fn level_in_quick_turn(time: usize, first_change: usize, bounces: &[usize]) -> bool {
    let Some(since_first) = time.checked_sub(first_change) else {
        return true;
    };
    let last = bounces.len() - 1;
    let change = (since_first / QUICK_STEP).min(last);
    let bouncing = (1..=bounces[change]).contains(&(since_first - change * QUICK_STEP));
    (change % 2 == 1) != bouncing
}

/// Turns at 200 steps a second, one step for each entry in `bounces`, then stops. An entry has the bounces of the first
/// and second line. Gives the directions sent.
fn quick_bouncing_turn(
    direction: Direction,
    lead: usize,
    bounces: &[(usize, usize)],
) -> Vec<HmiMessage> {
    let (first_bounces, second_bounces): (Vec<_>, Vec<_>) = bounces.iter().copied().unzip();
    messages_polled_every(HALF_MS, Controls::new(), async |controls| {
        let (first, second) = lines_in_order(controls, direction);
        for time in 0..(bounces.len() + 1) * QUICK_STEP {
            first.set(level_in_quick_turn(time, 0, &first_bounces));
            second.set(level_in_quick_turn(time, lead, &second_bounces));
            Timer::after(HALF_MS).await;
        }
    })
}

#[test]
#[req("SET-01")]
fn quick_turn_with_a_bouncing_second_line_is_not_reversed() {
    for direction in [Direction::Clockwise, Direction::CounterClockwise] {
        let sent = quick_bouncing_turn(direction, 4, &[(0, 2); 3]);
        // The second line settles only when the knob stops, so three steps look like one
        assert_eq!(sent, [HmiMessage::EncoderUpdate(direction)]);
    }
}

#[test]
#[req("SET-01")]
fn quick_turn_with_a_late_second_line_is_not_reversed() {
    for direction in [Direction::Clockwise, Direction::CounterClockwise] {
        // The second line settles low in the first step. It is still high from the second step when the first line
        // settles low in the third.
        let sent = quick_bouncing_turn(direction, 9, &[(2, 0), (2, 2), (0, 0)]);
        assert_eq!(sent, [HmiMessage::EncoderUpdate(direction)]);
    }
}

proptest! {
    /// Steps may be lost when the lines bounce for a large part of each step.
    #[test]
    #[req("SET-01")]
    fn quick_turn_with_bounces_is_never_reversed(
        clockwise: bool,
        lead in 1..QUICK_STEP,
        bounces in prop::collection::vec((0..=3_usize, 0..=3_usize), 1..12),
    ) {
        let direction = match clockwise {
            true => Direction::Clockwise,
            false => Direction::CounterClockwise,
        };
        let sent = quick_bouncing_turn(direction, lead, &bounces);
        let steps = sent.len();
        prop_assert!(steps <= bounces.len());
        prop_assert_eq!(sent, vec![HmiMessage::EncoderUpdate(direction); steps]);
    }
}

#[test]
#[req("SET-01")]
fn spike_just_before_a_step_does_not_reverse_it() {
    for direction in [Direction::Clockwise, Direction::CounterClockwise] {
        let sent = messages(async |controls| {
            let (first, second) = lines_in_order(controls, direction);
            second.set(false);
            wait_ms(1).await;
            second.set(true);
            wait_ms(1).await;
            first.set(false);
            wait_ms(2).await;
            second.set(false);
        });
        assert_eq!(sent, [HmiMessage::EncoderUpdate(direction)]);
    }
}

#[test]
#[req("SET-01")]
fn button_held_at_start_up_is_not_pressed_by_a_spike() {
    let controls = Controls::new();
    controls.button.set(false);
    let sent = messages_from(controls, async |controls| {
        controls.button.set(true);
        wait_ms(1).await;
        controls.button.set(false);
    });
    assert_eq!(sent, []);
}

/// Both lines change while the input code cannot run, as in a flash write. It then sees both changes at once.
#[test]
#[req("SET-01")]
fn step_whose_order_was_not_seen_is_ignored() {
    for direction in [Direction::Clockwise, Direction::CounterClockwise] {
        let sent = messages(async |controls| {
            controls.dt.set(false);
            controls.clk.set(false);
            wait_ms(SETTLED_MS).await;
            // The next step counts as usual
            let (first, second) = lines_in_order(controls, direction);
            turn(first, second, true).await;
        });
        assert_eq!(sent, [HmiMessage::EncoderUpdate(direction)]);
    }
}

/// On a coaster, the two lines are looked at a few microseconds apart, so the times are not quite the same.
#[test]
#[req("SET-01")]
fn step_with_almost_no_time_between_its_lines_is_ignored() {
    const POLL: Duration = Duration::from_micros(50);
    for direction in [Direction::Clockwise, Direction::CounterClockwise] {
        let sent = messages_polled_every(POLL, Controls::new(), async |controls| {
            let (first, second) = lines_in_order(controls, direction);
            first.set(false);
            Timer::after(POLL).await;
            second.set(false);
        });
        assert_eq!(sent, []);
    }
}

#[test]
#[req("SET-01")]
fn step_with_1_ms_between_its_lines_counts() {
    check_every_step_counts(10, 1);
}
