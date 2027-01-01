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

//! CT-LED: the LED task with the real controller, and a fake ring. LED-01, LED-02, LED-03, SET-08.
//!
//! Each test has its own channels.

mod common;

use common::leds::{Frame, LED_COUNT, Ring};
use common::{MemorySettings, leak, run_slowly, wait_ms};
use embassy_futures::select::select;
use embassy_sync::pubsub::PubSubChannel;
use smart_leds::{RGB8, gamma};
use smartcoaster_core::application::application_state::{
    ApplicationState as State, CalibrationStateSubstates as Step, ConfirmationId,
};
use smartcoaster_core::application::led_manager::LedManager;
use smartcoaster_core::application::messaging::{
    ApplicationChannel, ApplicationChannelPublisher, ApplicationData as Data,
    ApplicationMessage as Message,
};
use smartcoaster_core::drink_monitor::messaging::{
    DrinkMonitorChannel, DrinkMonitorChannelPublisher, DrinkMonitoringUpdate as Update,
    MonitoringStateSubstates as Substate,
};
use smartcoaster_core::led::led_controller::LedController;
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_test_macros::req;

const BLACK: RGB8 = RGB8::new(0, 0, 0);
const RED: RGB8 = RGB8::new(255, 0, 0);
const PURPLE: RGB8 = RGB8::new(191, 64, 191);
const VIOLET: RGB8 = RGB8::new(177, 3, 252);

const MONITORING_GREEN: RGB8 = RGB8::new(50, 168, 82);
const MONITORING_AMBER: RGB8 = RGB8::new(245, 203, 66);
const MONITORING_RED: RGB8 = RGB8::new(227, 54, 54);

const SCALE_ERROR: Substate = Substate::Error("Scale reading failed. Restart device");

/// What the user sees, with the time for one turn or pulse
#[derive(Debug, PartialEq)]
enum Pattern {
    Steady(RGB8),
    Pulse {
        colour: RGB8,
        ms: usize,
    },
    Turning {
        colour: RGB8,
        ms: usize,
    },
    Rainbow,
    /// One LED at a time
    Chase,
}

/// What is sent to the LEDs for a colour, at full brightness
fn shown(colour: RGB8) -> RGB8 {
    gamma([colour].into_iter()).next().unwrap()
}

/// The time between frames
const FRAME_MS: usize = 33;

/// The usual time between the frames in which this is true, after ones in which it is not
fn period(frames: &[Frame], is_true: impl Fn(&Frame) -> bool) -> usize {
    let starts: Vec<usize> = (1..frames.len())
        .filter(|i| is_true(&frames[*i]) && !is_true(&frames[i - 1]))
        .collect();
    assert!(starts.len() > 1, "it does not repeat");
    (starts[starts.len() - 1] - starts[0]) * FRAME_MS / (starts.len() - 1)
}

fn sum(led: &RGB8) -> u32 {
    u32::from(led.r) + u32::from(led.g) + u32::from(led.b)
}

struct Leds<'a> {
    application: ApplicationChannelPublisher<'static>,
    monitor: DrinkMonitorChannelPublisher<'static>,
    ring: &'a Ring,
}

impl Leds<'_> {
    async fn enter(&self, state: State) {
        self.application
            .publish(Message::ApplicationStateUpdate(state))
            .await;
    }

    async fn set(&self, data: Data) {
        self.application
            .publish(Message::ApplicationDataUpdate(data))
            .await;
    }

    /// Sends the drink monitor's rates, in ml an hour
    async fn rates(&self, last_hour: f32, target: f32) {
        self.monitor
            .publish(Update::LastHourConsumptionRate(last_hour))
            .await;
        self.monitor.publish(Update::TargetRate(target)).await;
    }

    async fn substate(&self, substate: Substate) {
        self.monitor
            .publish(Update::UpdateMonitoringSubstate(substate))
            .await;
    }

    async fn frames(&self, ms: u64) -> Vec<Frame> {
        wait_ms(2 * FRAME_MS as u64).await;
        self.ring.0.take();
        wait_ms(ms).await;
        self.ring.0.take()
    }

    /// Watches the ring for long enough to see each pattern repeat
    async fn pattern(&self) -> Pattern {
        let frames = self.frames(25_000).await;
        let leds = || frames.iter().flatten();
        let brightest = *leds().max_by_key(|led| sum(led)).unwrap();
        if frames.iter().all(|frame| *frame == [frame[0]; LED_COUNT]) {
            if frames.iter().all(|frame| *frame == frames[0]) {
                return Pattern::Steady(brightest);
            }
            assert!(leds().any(|led| *led == BLACK), "not dark between pulses");
            let ms = period(&frames, |frame| sum(&frame[0]) > sum(&brightest) / 2);
            return Pattern::Pulse {
                colour: brightest,
                ms,
            };
        }
        let lit = |frame: &Frame| frame.iter().filter(|led| **led != BLACK).count();
        if frames.iter().all(|frame| lit(frame) == 1) {
            return Pattern::Chase;
        }
        let has = |test: fn(&RGB8) -> bool| frames[0].iter().any(test);
        if has(|led| led.r > 200) && has(|led| led.g > 200) && has(|led| led.b > 200) {
            return Pattern::Rainbow;
        }
        // LED 0 is at its brightest at the start of each turn
        Pattern::Turning {
            colour: brightest,
            ms: period(&frames, |frame| frame[0] == brightest),
        }
    }

    #[track_caller]
    fn expect(&self, expected: Pattern) -> impl Future<Output = ()> {
        let caller = core::panic::Location::caller();
        async move {
            let seen = self.pattern().await;
            assert!(
                matches(&seen, &expected),
                "{seen:?} is not {expected:?} at {caller}"
            );
        }
    }
}

/// Speeds may differ by 5%. A pulse may not reach its full colour, because it is shown only at each frame.
fn matches(seen: &Pattern, expected: &Pattern) -> bool {
    let near = |a: usize, b: usize| a.abs_diff(b) * 20 <= b;
    let nearly = |a: RGB8, b: RGB8| {
        let pairs = a.iter().zip(b.iter()).collect::<Vec<_>>();
        pairs.iter().all(|(a, b)| a.abs_diff(*b) <= 10)
    };
    match (seen, expected) {
        (Pattern::Steady(a), Pattern::Steady(b)) => *a == shown(*b),
        (Pattern::Pulse { colour: a, ms: x }, Pattern::Pulse { colour: b, ms: y }) => {
            nearly(*a, shown(*b)) && near(*x, *y)
        }
        (Pattern::Turning { colour: a, ms: x }, Pattern::Turning { colour: b, ms: y }) => {
            *a == shown(*b) && near(*x, *y)
        }
        (seen, expected) => seen == expected,
    }
}

fn turning(colour: RGB8, ms: usize) -> Pattern {
    Pattern::Turning { colour, ms }
}

fn pulse(colour: RGB8) -> Pattern {
    Pattern::Pulse { colour, ms: 396 }
}

fn full_brightness() -> MemorySettings {
    MemorySettings::with(&[(
        SettingsAccessorId::SystemLedBrightness,
        SettingValue::SmallUInt(255),
    )])
}

/// Runs the LED task until the script ends
fn with_leds(settings: &MemorySettings, script: impl AsyncFnOnce(Leds<'_>)) {
    let application: &ApplicationChannel = leak(PubSubChannel::new());
    let updates: &DrinkMonitorChannel = leak(PubSubChannel::new());
    let ring = Ring::default();
    let leds = Leds {
        application: application.publisher().unwrap(),
        monitor: updates.publisher().unwrap(),
        ring: &ring,
    };
    run_slowly(async {
        let controller = LedController::new(&ring, settings).await;
        let mut task = LedManager::new(
            controller,
            application.subscriber().unwrap(),
            updates.subscriber().unwrap(),
        );
        select(task.run(), script(leds)).await;
    });
}

#[test]
#[req("LED-02")]
fn each_state_has_its_pattern() {
    with_leds(&full_brightness(), async |leds| {
        leds.expect(Pattern::Steady(BLACK)).await;
        for (state, pattern) in [
            (State::Settings, Pattern::Steady(PURPLE)),
            (State::TestScreen, Pattern::Chase),
            (State::AboutScreen, Pattern::Rainbow),
            (State::ErrorScreenWithMessage("Broken"), pulse(RED)),
            (State::Startup, Pattern::Steady(BLACK)),
        ] {
            leds.enter(state).await;
            leds.expect(pattern).await;
        }
    });
}

#[test]
#[req("LED-02")]
fn each_calibration_step_has_its_pattern() {
    with_leds(&full_brightness(), async |leds| {
        leds.enter(State::Settings).await;
        leds.enter(State::Calibration).await;
        for (step, pattern) in [
            (Step::Tare, Pattern::Steady(RED)),
            (Step::Wait, Pattern::Steady(RED)),
            (Step::Calibration(500), pulse(VIOLET)),
            (Step::Wait, pulse(VIOLET)),
            (Step::CalibrationDone, turning(RGB8::new(0, 255, 0), 1055)),
        ] {
            leds.set(Data::CalibrationSubstate(step)).await;
            leds.expect(pattern).await;
        }
    });
}

#[test]
#[req("LED-02")]
fn other_screens_keep_the_settings_pattern() {
    with_leds(&full_brightness(), async |leds| {
        leds.enter(State::Settings).await;
        for state in [
            State::NumberEntry(SettingsAccessorId::MonitoringTargetDaily),
            State::TimeEntry(SettingsAccessorId::MonitoringDailyTargetTime),
            State::DateTimeEntry(SettingsAccessorId::MonitoringDailyTargetTime),
            State::ConfirmationScreen(ConfirmationId::ClearHistoricalConsumptionLog),
            State::ConfirmationScreen(ConfirmationId::ClearErrorLog),
            State::SetSystemDateTime,
            State::HeapStatus,
            State::ErrorLog,
        ] {
            leds.enter(state).await;
            // The drink monitor carries on, and does not change the LEDs
            leds.rates(0.0, 500.0).await;
            leds.expect(Pattern::Steady(PURPLE)).await;
        }
    });
}

#[test]
#[req("LED-01")]
fn colour_shows_how_far_the_rate_is_behind_the_target() {
    with_leds(&full_brightness(), async |leds| {
        leds.enter(State::Monitoring).await;
        for (last_hour, target, colour, ms) in [
            (500.0, 100.0, MONITORING_GREEN, 4060),
            (100.0, 100.0, MONITORING_GREEN, 4060),
            // Each limit follows another colour, to show that it changes
            (100.0, 1000.0, MONITORING_RED, 1390),
            (100.0, 150.0, MONITORING_GREEN, 4060),
            (100.0, 150.5, MONITORING_AMBER, 4060),
            (100.0, 300.0, MONITORING_AMBER, 4060),
            (100.0, 300.5, MONITORING_RED, 1390),
            (0.0, 2000.0, MONITORING_RED, 1390),
            (100.0, 120.0, MONITORING_GREEN, 4060),
        ] {
            leds.rates(last_hour, target).await;
            leds.expect(turning(colour, ms)).await;
        }
    });
}

#[test]
#[req("LED-01")]
fn colour_shows_the_amount_left_in_the_final_hour() {
    with_leds(&full_brightness(), async |leds| {
        leds.enter(State::Monitoring).await;
        leds.monitor.publish(Update::LastHour(true)).await;
        for (left, colour, ms) in [
            (1000.0, MONITORING_RED, 1390),
            (50.0, MONITORING_GREEN, 4060),
            (50.5, MONITORING_AMBER, 4060),
            (200.0, MONITORING_AMBER, 4060),
            (200.5, MONITORING_RED, 1390),
        ] {
            // Far more than the target was drunk in the last hour
            leds.rates(1000.0, left).await;
            leds.expect(turning(colour, ms)).await;
        }
        leds.monitor.publish(Update::LastHour(false)).await;
        leds.expect(turning(MONITORING_GREEN, 4060)).await;
    });
}

#[test]
#[req("SET-08")]
fn new_brightness_is_used_at_once_and_saved() {
    let settings = full_brightness();
    with_leds(&settings, async |leds| {
        leds.enter(State::Settings).await;
        let full = leds.frames(100).await[0][0];
        leds.set(Data::LedBrightness(128)).await;
        let half = leds.frames(100).await[0][0];
        assert!(half.r > 0 && half.r < full.r, "{half:?}");
        assert_eq!(
            settings.value(SettingsAccessorId::SystemLedBrightness),
            Some(SettingValue::SmallUInt(128))
        );
        leds.set(Data::LedBrightness(0)).await;
        leds.expect(Pattern::Steady(BLACK)).await;
        // Off also applies to a new pattern
        leds.enter(State::ErrorScreenWithMessage("Broken")).await;
        leds.expect(Pattern::Steady(BLACK)).await;
    });
}

#[test]
#[req("LED-03")]
fn there_are_30_frames_a_second() {
    with_leds(&full_brightness(), async |leds| {
        leds.enter(State::Monitoring).await;
        let frames = leds.frames(10_000).await.len();
        assert!((300..=304).contains(&frames), "{frames} in 10 s");

        // Messages that arrive faster than the frames do not delay them
        leds.ring.0.take();
        for _ in 0..1000 {
            leds.monitor
                .publish(Update::LastHourConsumptionRate(1.0))
                .await;
            wait_ms(1).await;
        }
        let frames = leds.ring.0.take().len();
        assert!((30..=31).contains(&frames), "{frames} in 1 s");
    });
}

#[test]
#[req("LED-02")]
fn scale_error_while_monitoring_is_shown() {
    with_leds(&full_brightness(), async |leds| {
        leds.enter(State::Monitoring).await;
        leds.rates(100.0, 100.0).await;
        leds.expect(turning(MONITORING_GREEN, 4060)).await;

        leds.substate(SCALE_ERROR).await;
        leds.expect(pulse(RED)).await;
        // The regular updates do not hide it
        leds.rates(100.0, 1000.0).await;
        leds.expect(pulse(RED)).await;

        // Like the message on the screen, it stays until a vessel is moved
        for substate in [Substate::VesselPlaced, Substate::VesselRemoved] {
            leds.substate(SCALE_ERROR).await;
            leds.expect(pulse(RED)).await;
            leds.substate(substate).await;
            leds.expect(turning(MONITORING_RED, 1390)).await;
        }
    });
}

#[test]
#[req("LED-02")]
fn scale_error_is_shown_only_while_monitoring() {
    with_leds(&full_brightness(), async |leds| {
        leds.enter(State::Settings).await;
        leds.substate(SCALE_ERROR).await;
        leds.expect(Pattern::Steady(PURPLE)).await;

        // Without waiting for the drink monitor
        leds.enter(State::Monitoring).await;
        leds.expect(pulse(RED)).await;

        leds.enter(State::Settings).await;
        leds.expect(Pattern::Steady(PURPLE)).await;
        leds.substate(Substate::VesselPlaced).await;
        leds.expect(Pattern::Steady(PURPLE)).await;
        leds.enter(State::Monitoring).await;
        leds.rates(100.0, 100.0).await;
        leds.expect(turning(MONITORING_GREEN, 4060)).await;
    });
}

#[test]
#[req("LED-01")]
fn progress_is_shown_as_soon_as_settings_are_left() {
    with_leds(&full_brightness(), async |leds| {
        leds.enter(State::Monitoring).await;
        leds.rates(100.0, 100.0).await;
        leds.expect(turning(MONITORING_GREEN, 4060)).await;
        leds.enter(State::Settings).await;
        leds.expect(Pattern::Steady(PURPLE)).await;

        // Without waiting for the drink monitor
        leds.enter(State::Monitoring).await;
        leds.expect(turning(MONITORING_GREEN, 4060)).await;

        // Figures that arrive while the settings are open are used
        leds.enter(State::Settings).await;
        leds.rates(100.0, 1000.0).await;
        leds.expect(Pattern::Steady(PURPLE)).await;
        leds.enter(State::Monitoring).await;
        leds.expect(turning(MONITORING_RED, 1390)).await;
    });
}

#[test]
#[req("LED-01")]
fn no_progress_is_shown_before_there_are_figures() {
    with_leds(&full_brightness(), async |leds| {
        leds.enter(State::Startup).await;
        leds.enter(State::Monitoring).await;
        leds.expect(Pattern::Steady(BLACK)).await;
        leds.enter(State::Settings).await;
        leds.expect(Pattern::Steady(PURPLE)).await;
        leds.enter(State::Monitoring).await;
        leds.expect(Pattern::Steady(BLACK)).await;

        leds.rates(100.0, 100.0).await;
        leds.expect(turning(MONITORING_GREEN, 4060)).await;
    });
}
