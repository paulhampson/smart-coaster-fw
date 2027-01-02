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

//! CT-DSP, in part: the display manager on the executor and timer queue that the coaster uses. DSP-18.
//!
//! One test only, because the time and the executor's tasks are `static`.

#[path = "../../smartcoaster-core/tests/common/display.rs"]
#[allow(dead_code, reason = "this test program uses only a part of the module")]
mod display;

use core::cell::RefCell;
use core::ptr::null_mut;
use core::task::Waker;
use critical_section::Mutex;
use display::{APPLICATION, Panel, display_manager};
use embassy_executor::raw::Executor;
use embassy_time::{Duration, Instant};
use embassy_time_driver::Driver;
use embassy_time_queue_utils::Queue;
use smartcoaster_core::application::application_state::ApplicationState;
use smartcoaster_core::application::messaging::ApplicationMessage;
use smartcoaster_core::hmi::messaging::HmiMessage;
use smartcoaster_core::hmi::rotary_encoder::Direction;
use smartcoaster_core::storage::settings::{
    SettingError, SettingValue, SettingsAccessor, SettingsAccessorId,
};
use smartcoaster_test_macros::req;

const TURN: ApplicationMessage =
    ApplicationMessage::HmiInput(HmiMessage::EncoderUpdate(Direction::Clockwise));
const MENU: ApplicationMessage =
    ApplicationMessage::ApplicationStateUpdate(ApplicationState::Settings);

/// How long a task takes to set a timer. On the coaster, a timer can expire while a task sets the next one.
const TIME_TO_SET: u64 = 10;

/// A clock that moves on while timers are set. It uses the queue in the same way as the driver of `embassy-rp`.
struct Clock(Mutex<RefCell<(u64, Queue)>>);

embassy_time_driver::time_driver_impl!(static CLOCK: Clock = Clock(Mutex::new(RefCell::new((0, Queue::new())))));

impl Clock {
    /// Moves the time on, and wakes the tasks whose timers have expired, as the timer interrupt does.
    fn advance(&self, micros: u64) {
        critical_section::with(|cs| {
            let (now, queue) = &mut *self.0.borrow_ref_mut(cs);
            *now += micros;
            queue.next_expiration(*now);
        });
    }
}

impl Driver for Clock {
    fn now(&self) -> u64 {
        critical_section::with(|cs| self.0.borrow_ref(cs).0)
    }

    fn schedule_wake(&self, at: u64, waker: &Waker) {
        self.advance(TIME_TO_SET);
        critical_section::with(|cs| {
            let (now, queue) = &mut *self.0.borrow_ref_mut(cs);
            if queue.schedule_wake(at, waker) {
                queue.next_expiration(*now);
            }
        });
    }
}

/// The executor calls this when a task is woken. `run_for` polls all the time, so there is nothing to do.
#[unsafe(export_name = "__pender")]
fn pender(_context: *mut ()) {}

/// Runs the tasks for some time, and says whether the screen was redrawn.
fn run_for(executor: &'static Executor, panel: &Panel, time: Duration) -> bool {
    let (end, frames) = (Instant::now() + time, panel.frames());
    while Instant::now() < end {
        // Safety: `pender` does not call this, and there is only one thread
        unsafe { executor.poll() };
        CLOCK.advance(5);
    }
    panel.frames() > frames
}

/// No settings are stored, so every one has its default.
struct NoSettings;

impl SettingsAccessor for NoSettings {
    type Error = SettingError;

    async fn get_setting(&self, _: SettingsAccessorId) -> Option<SettingValue> {
        None
    }

    async fn save_setting(
        &self,
        _: SettingsAccessorId,
        _: SettingValue,
    ) -> Result<(), SettingError> {
        Ok(())
    }
}

#[embassy_executor::task]
async fn display_task(panel: Panel) {
    display_manager(&panel, &NoSettings).await.run().await;
}

#[test]
#[req("DSP-18")]
fn redraws_go_on_after_input_at_any_time() {
    let executor: &'static Executor = Box::leak(Box::new(Executor::new(null_mut())));
    let panel = Panel::default();
    let spawner = executor.spawner();
    spawner.spawn(display_task(panel.clone())).unwrap();
    run_for(executor, &panel, Duration::from_millis(1000));
    let application = APPLICATION.publisher().unwrap();
    application.publish_immediate(MENU);

    // The regular redraw is every 200 ms, so each step is 5 µs closer to it than the one before
    for _ in 0..400 {
        application.publish_immediate(TURN);
        run_for(executor, &panel, Duration::from_micros(100_000 - 5));
    }

    for _ in 0..3 {
        let redraw = run_for(executor, &panel, Duration::from_millis(210));
        assert!(redraw, "no regular redraw");
    }

    // Just after a regular redraw and the pause that follows it
    while !run_for(executor, &panel, Duration::from_millis(1)) {}
    run_for(executor, &panel, Duration::from_millis(50));

    // The second of two steps comes in the pause after a redraw, so it waits for a timer. The time allowed for it ends
    // well before the next regular redraw, which would show it too
    application.publish_immediate(TURN);
    let redraw = run_for(executor, &panel, Duration::from_millis(5));
    assert!(redraw, "the first step is not drawn at once");
    let before = panel.frame();
    application.publish_immediate(TURN);
    run_for(executor, &panel, Duration::from_millis(60));
    assert!(panel.frame() != before, "the step is not on the screen");
}
