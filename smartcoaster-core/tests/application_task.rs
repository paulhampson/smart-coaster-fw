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

//! CT-APP: the application state machine, with fake input, screens, scale and drink monitor. WGH-02, WGH-05, MON-09,
//! DSP-02, DSP-10, NVM-05, SET-02, SET-09, SET-10, SYS-02.
//!
//! Each test has its own channels. The ones that also run the real drink monitor begin with `clean_start`.

mod common;

use chrono::{NaiveDate, NaiveTime, TimeDelta};
use common::drink_monitor::{
    self, STORAGE, Sent, assert_last, clean_start, log_config, run_monitor,
    run_monitor_with_storage, substates,
};
use common::{
    LOG_RANGE, MemorySettings, RamFlash, SETTINGS_RANGE, leak, run_in_steps, run_slowly, wait_ms,
    with_pauses,
};
use core::alloc::{GlobalAlloc, Layout};
use core::ops::ControlFlow;
use embassy_futures::select::{Either3, select3};
use embassy_sync::pubsub::PubSubChannel;
use embassy_time::Duration;
use embedded_alloc::LlffHeap as Heap;
use smartcoaster_core::application::application_manager::ApplicationManager;
use smartcoaster_core::application::application_state::{
    ApplicationState as State, CalibrationStateSubstates as Step, ConfirmationId,
};
use smartcoaster_core::application::messaging::{
    ApplicationChannel, ApplicationData as Data, ApplicationMessage as Message,
};
use smartcoaster_core::drink_monitor::log_data::DrinkMonitorLogData;
use smartcoaster_core::drink_monitor::messaging::{
    DrinkMonitorChannel, DrinkMonitoringUpdate as Update, MonitoringStateSubstates as Substate,
};
use smartcoaster_core::hmi::messaging::{
    HmiChannel, HmiChannelPublisher, HmiMessage, UiActionChannel, UiActionChannelPublisher,
    UiRequestMessage as Request,
};
use smartcoaster_core::hmi::rotary_encoder::Direction;
use smartcoaster_core::hmi::screens::settings_menu::monitoring_options::MonitoringTargetPeriodOptions;
use smartcoaster_core::storage::error_log::{ERROR_LOG, ErrorKind};
use smartcoaster_core::storage::historical::accessor::HistoricalLogAccessor;
use smartcoaster_core::storage::historical::manager::{move_former_log, process_log_queues};
use smartcoaster_core::storage::historical::{LogEncodeDecode, RetrievedLogEntry};
use smartcoaster_core::storage::settings::messaging::{
    SETTINGS_CHANNEL, SettingData, SettingsMessage,
};
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessor, SettingsAccessorId};
use smartcoaster_core::storage::storage_manager::{LogRecord, StorageManager, StoredLogConfig};
use smartcoaster_core::storage::storage_task::UPDATE_MODE_REQUEST;
use smartcoaster_core::weight::WeighingSystem;
use smartcoaster_test_macros::req;
use std::cell::{Cell, RefCell};

const TURN: HmiMessage = HmiMessage::EncoderUpdate(Direction::Clockwise);
const TURN_BACK: HmiMessage = HmiMessage::EncoderUpdate(Direction::CounterClockwise);
const PRESS: HmiMessage = HmiMessage::PushButtonPressed(true);
const RELEASE: HmiMessage = HmiMessage::PushButtonPressed(false);
const INPUTS: [HmiMessage; 4] = [TURN, TURN_BACK, PRESS, RELEASE];

/// States that are left only when their screen asks for it
const SCREENS: [State; 12] = [
    State::NumberEntry(SettingsAccessorId::MonitoringTargetDaily),
    State::NumberEntry(SettingsAccessorId::MonitoringTargetHourly),
    State::NumberEntry(SettingsAccessorId::EmptyCoasterLimitGrams),
    State::TimeEntry(SettingsAccessorId::MonitoringDailyTargetTime),
    State::DateTimeEntry(SettingsAccessorId::MonitoringDailyTargetTime),
    State::ConfirmationScreen(ConfirmationId::ClearHistoricalConsumptionLog),
    State::ConfirmationScreen(ConfirmationId::ClearErrorLog),
    State::ConfirmationScreen(ConfirmationId::StartUpdateMode),
    State::SetSystemDateTime,
    State::HeapStatus,
    State::ErrorLog,
    State::AboutScreen,
];

/// How long each step of calibration takes
const SCALE_STEP_MS: u64 = 2000;
const READING_MS: u64 = 250;

/// Records what it is asked to do. One of the steps can fail.
#[derive(Default)]
struct FakeScale {
    calls: RefCell<Vec<String>>,
    fails_at: Option<&'static str>,
    readings_fail: Cell<bool>,
    /// An error from before is waiting to be read
    has_old_error: Cell<bool>,
}

impl FakeScale {
    async fn step(&self, call: String) -> Result<(), ()> {
        let fails = self.fails_at == Some(call.as_str());
        self.calls.borrow_mut().push(call);
        wait_ms(SCALE_STEP_MS).await;
        if fails { Err(()) } else { Ok(()) }
    }
}

impl WeighingSystem for &FakeScale {
    type Error = ();

    async fn stabilize_measurements(&mut self) -> Result<(), ()> {
        self.step("stabilise".into()).await
    }

    async fn tare(&mut self) -> Result<(), ()> {
        self.step("tare".into()).await
    }

    async fn calibrate(&mut self, mass: f32) -> Result<(), ()> {
        self.step(format!("calibrate {mass}")).await
    }

    async fn get_instantaneous_weight_grams(&mut self) -> Result<f32, ()> {
        unimplemented!("not used by the application manager")
    }

    async fn get_reading(&mut self) -> Result<f32, ()> {
        if self.has_old_error.take() {
            return Err(());
        }
        wait_ms(READING_MS).await;
        if self.readings_fail.get() {
            return Err(());
        }
        Ok(12.5)
    }

    fn discard_old_readings(&mut self) {
        self.has_old_error.set(false);
    }
}

/// A running application manager. The test takes the place of the tasks around it.
struct Application<'a> {
    requests: UiActionChannelPublisher<'static>,
    input: HmiChannelPublisher<'static>,
    heap: &'static Heap,
    seen: &'a RefCell<Vec<Message>>,
}

impl Application<'_> {
    /// Everything sent to the other tasks since the last time this was called
    async fn seen(&self) -> Vec<Message> {
        wait_ms(5).await;
        self.seen.take()
    }

    fn request(&self, request: Request) {
        self.requests.publish_immediate(request);
    }

    fn input(&self, input: HmiMessage) {
        self.input.publish_immediate(input);
    }

    /// Asks for a state, as a screen does, and gives what was sent after the change
    #[track_caller]
    fn go_to(&self, state: State) -> impl Future<Output = Vec<Message>> {
        let caller = core::panic::Location::caller();
        async move {
            self.request(Request::ChangeState(state));
            let mut seen = self.seen().await;
            assert!(!seen.is_empty(), "no change to {state:?} at {caller}");
            assert_eq!(seen.remove(0), Message::ApplicationStateUpdate(state));
            seen
        }
    }
}

/// 4 KB, with some in use
fn heap() -> &'static Heap {
    const SIZE: usize = 4096;
    let heap = leak(Heap::empty());
    let memory = Box::leak(vec![0_u64; SIZE / 8].into_boxed_slice());
    // SAFETY: the memory is never freed or used for anything else, and the heap is set up once
    unsafe { heap.init(memory.as_mut_ptr() as usize, SIZE) };
    // SAFETY: the size is not zero
    let used = unsafe { heap.alloc(Layout::new::<[u8; 100]>()) };
    assert!(!used.is_null());
    heap
}

/// Runs the application manager until the script ends
async fn run_application(
    application: &'static ApplicationChannel,
    updates: &'static DrinkMonitorChannel,
    scale: &FakeScale,
    script: impl AsyncFnOnce(Application<'_>),
) {
    let requests: &'static UiActionChannel = leak(PubSubChannel::new());
    let input: &'static HmiChannel = leak(PubSubChannel::new());
    let heap = heap();
    let seen = RefCell::new(Vec::new());
    let mut subscriber = application.subscriber().unwrap();
    let mut manager = ApplicationManager::new(application.publisher().unwrap(), scale, heap);

    let run = manager.run(
        requests.subscriber().unwrap(),
        input.subscriber().unwrap(),
        updates.subscriber().unwrap(),
    );
    let receiver = async {
        loop {
            let message = subscriber.next_message_pure().await;
            seen.borrow_mut().push(message);
        }
    };
    let script = script(Application {
        requests: requests.publisher().unwrap(),
        input: input.publisher().unwrap(),
        heap,
        seen: &seen,
    });
    match select3(run, receiver, script).await {
        Either3::First(()) | Either3::Second(()) => panic!("the application manager stopped"),
        Either3::Third(()) => {}
    }
}

/// Runs a script with a fake drink monitor, once the application is monitoring
fn with_application(
    scale: &FakeScale,
    script: impl AsyncFnOnce(Application<'_>, &'static DrinkMonitorChannel),
) {
    let updates = leak(PubSubChannel::new());
    run_slowly(run_application(
        leak(PubSubChannel::new()),
        updates,
        scale,
        async |application| {
            assert_eq!(
                application.seen().await,
                [State::Startup, State::Monitoring].map(Message::ApplicationStateUpdate)
            );
            script(application, updates).await;
        },
    ));
}

fn step(step: Step) -> Message {
    Message::ApplicationDataUpdate(Data::CalibrationSubstate(step))
}

#[test]
#[req("SET-02", "SET-09", "SET-10", "SYS-02", "SET-15")]
fn every_screen_is_entered_and_left_on_request() {
    with_application(&FakeScale::default(), async |application, _| {
        for screen in SCREENS {
            assert_eq!(application.go_to(State::Settings).await, []);
            let details = application.go_to(screen).await;
            if screen == State::HeapStatus {
                let (used, free) = (application.heap.used(), application.heap.free());
                assert!(used > 0 && used < free);
                let status = Message::ApplicationDataUpdate(Data::HeapStatus { used, free });
                assert_eq!(details, [status]);
            } else {
                assert_eq!(details, []);
            }
        }
        assert_eq!(application.go_to(State::Settings).await, []);
        assert_eq!(application.go_to(State::Monitoring).await, []);
    });
}

#[test]
#[req("DSP-02", "SET-02", "SET-09")]
fn every_input_is_passed_to_the_screen() {
    with_application(&FakeScale::default(), async |application, _| {
        let states = [State::Monitoring, State::Settings];
        for state in states.into_iter().chain(SCREENS) {
            application.go_to(state).await;
            for input in INPUTS {
                application.input(input);
                // Nothing else is sent, so the state does not change
                assert_eq!(
                    application.seen().await,
                    [Message::HmiInput(input)],
                    "in {state:?}"
                );
            }
        }
    });
}

/// The display says when it is off. The input that turns it on again does nothing else, in any state.
#[test]
#[req("DSP-10")]
fn input_while_the_display_is_off_only_wakes_it() {
    with_application(&FakeScale::default(), async |application, _| {
        let states = [State::Monitoring, State::Settings];
        for state in states.into_iter().chain(SCREENS) {
            application.go_to(state).await;
            for first in INPUTS {
                application.request(Request::DisplayIsOn(false));
                application.input(first);
                assert_eq!(
                    application.seen().await,
                    [Message::WakeDisplay],
                    "{first:?} in {state:?}"
                );
                // The release belongs to the press that woke the display
                if first == PRESS {
                    application.input(RELEASE);
                    assert_eq!(application.seen().await, [], "in {state:?}");
                }
                for next in [TURN, PRESS, RELEASE] {
                    application.input(next);
                    assert_eq!(application.seen().await, [Message::HmiInput(next)]);
                }
            }

            // Only the first of several quick steps, also while the button that woke the display is held
            application.request(Request::DisplayIsOn(false));
            for input in [PRESS, TURN, TURN, RELEASE] {
                application.input(input);
            }
            let turn = Message::HmiInput(TURN);
            assert_eq!(
                application.seen().await,
                [Message::WakeDisplay, turn.clone(), turn]
            );

            // A vessel can turn the display on too
            application.request(Request::DisplayIsOn(false));
            application.request(Request::DisplayIsOn(true));
            application.input(PRESS);
            assert_eq!(application.seen().await, [Message::HmiInput(PRESS)]);
        }
    });
}

/// The application manager uses the button itself here.
#[test]
#[req("DSP-10", "WGH-02", "SYS-02")]
fn a_press_that_wakes_the_display_does_not_calibrate_or_leave_test_mode() {
    let scale = FakeScale {
        fails_at: Some("calibrate 500"),
        ..Default::default()
    };
    with_application(&scale, async |application, _| {
        application.go_to(State::TestScreen).await;
        for (held, leaves) in [(PRESS, false), (PRESS, true)] {
            application.request(Request::DisplayIsOn(leaves));
            application.input(held);
            wait_ms(2100).await;
            application.input(RELEASE);
            let left = Message::ApplicationStateUpdate(State::Settings);
            assert_eq!(application.seen().await.contains(&left), leaves);
        }

        application.go_to(State::Calibration).await;
        let calls = || scale.calls.borrow().len();
        for (calls_before, calls_after) in [(0, 2), (2, 3)] {
            application.request(Request::DisplayIsOn(false));
            application.input(PRESS);
            application.input(RELEASE);
            assert_eq!(application.seen().await, [Message::WakeDisplay]);
            wait_ms(2 * SCALE_STEP_MS).await;
            assert_eq!(calls(), calls_before, "it has gone on");
            application.input(PRESS);
            wait_ms(2 * SCALE_STEP_MS + 100).await;
            assert_eq!(calls(), calls_after, "it has not gone on");
            application.seen().await;
        }

        // Now on the error screen
        for input in INPUTS {
            application.request(Request::DisplayIsOn(false));
            application.input(input);
            assert_eq!(application.seen().await, [Message::WakeDisplay]);
        }
    });
}

#[test]
#[req("DSP-10", "SET-10")]
fn settings_are_passed_on() {
    with_application(&FakeScale::default(), async |application, _| {
        application.go_to(State::Settings).await;
        for (request, data) in [
            (Request::ChangeLedBrightness(11), Data::LedBrightness(11)),
            (
                Request::ChangeDisplayBrightness(22),
                Data::DisplayBrightness(22),
            ),
            (Request::ChangeDisplayTimeout(33), Data::DisplayTimeout(33)),
        ] {
            application.request(request);
            assert_eq!(
                application.seen().await,
                [Message::ApplicationDataUpdate(data)]
            );
        }
        // The history can be cleared only from the screen that asks first
        application.request(Request::ClearHistoricalConsumptionLog());
        assert_eq!(application.seen().await, []);

        let confirm = State::ConfirmationScreen(ConfirmationId::ClearHistoricalConsumptionLog);
        application.go_to(confirm).await;
        application.request(Request::ClearHistoricalConsumptionLog());
        application.request(Request::ChangeState(State::Settings));
        assert_eq!(
            application.seen().await,
            [
                Message::ClearHistoricalConsumptionLog,
                Message::ApplicationStateUpdate(State::Settings)
            ]
        );
    });
}

#[test]
#[req("MON-09")]
fn drink_updates_are_passed_on_while_monitoring() {
    with_application(&FakeScale::default(), async |application, updates| {
        let monitor = updates.publisher().unwrap();
        for update in [
            Update::Consumption(1.0),
            Update::DayAverageHourlyConsumptionRate(2.0),
            Update::LastHourConsumptionRate(3.0),
            Update::TargetRate(4.0),
            Update::TotalConsumed(5.0),
            Update::TargetConsumption(6.0),
            Update::TargetMode(MonitoringTargetPeriodOptions::Hourly),
            Update::UpdateMonitoringSubstate(Substate::Error("An error")),
            Update::LastHour(true),
        ] {
            monitor.publish(update).await;
            assert_eq!(
                application.seen().await,
                [Message::ApplicationDataUpdate(Data::MonitoringUpdate(
                    update
                ))]
            );
        }
    });
}

#[test]
#[req("MON-09")]
fn drink_updates_are_read_in_every_state() {
    // Not the error screen, because the coaster must be restarted then
    let states = [
        State::Monitoring,
        State::Settings,
        State::TestScreen,
        State::Calibration,
    ];
    let mut blocked = Vec::new();
    for state in states.into_iter().chain(SCREENS) {
        with_application(&FakeScale::default(), async |application, updates| {
            application.go_to(state).await;
            let monitor = updates.publisher().unwrap();
            for n in 0..30 {
                if monitor
                    .try_publish(Update::TotalConsumed(n as f32))
                    .is_err()
                {
                    blocked.push(state);
                    break;
                }
                wait_ms(10).await;
            }
        });
    }
    assert!(!blocked.contains(&State::Monitoring));
    assert_eq!(blocked, [], "the drink monitor has to wait in these states");
}

#[test]
#[req("MON-09")]
fn monitoring_and_input_carry_on_during_30_minutes_in_settings() {
    let sent = Sent::default();
    let scale = drink_monitor::Scale(Cell::new(Ok(500.0)));
    let app_scale = FakeScale::default();
    let settings = MemorySettings::default();
    let date = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();

    run_in_steps(Duration::from_millis(10), async {
        let now = date.and_hms_opt(10, 0, 0).unwrap();
        clean_start(&RamFlash::new(), now).await;
        let script = run_application(
            &drink_monitor::APPLICATION,
            &drink_monitor::UPDATES,
            &app_scale,
            async |application| {
                wait_ms(5000).await;
                application.seen().await;
                sent.take();
                application.go_to(State::Settings).await;
                let mut inputs_passed_on = 0;
                for minute in 0..30 {
                    match minute {
                        10 => scale.0.set(Ok(0.0)),
                        11 => scale.0.set(Ok(350.0)),
                        _ => {}
                    }
                    wait_ms(60_000).await;
                    application.input(TURN);
                    wait_ms(100).await;
                    let seen = application.seen().await;
                    if seen.contains(&Message::HmiInput(TURN)) {
                        inputs_passed_on += 1;
                    }
                }
                let updates = sent.take();
                assert_eq!(
                    (
                        substates(&updates),
                        updates.contains(&Update::TotalConsumed(150.0)),
                        inputs_passed_on
                    ),
                    (
                        vec![Substate::VesselRemoved, Substate::VesselPlaced],
                        true,
                        30
                    ),
                    "vessel changes, drink counted, inputs passed on"
                );
            },
        );
        run_monitor(&scale, &settings, &sent, script).await;
    });
}

/// At the first start after an update, the drink monitor waits for its log until the old records have been moved.
#[test]
#[req("DSP-02", "NVM-05", "SET-10", "MON-08")]
fn input_carries_on_while_old_records_are_moved() {
    const RECORDS: u32 = 300;
    let former = StoredLogConfig {
        storage_range: SETTINGS_RANGE.end..SETTINGS_RANGE.end + LOG_RANGE.end,
        allow_overwrite_old: true,
    };
    let date = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
    let midnight = date.and_hms_opt(0, 0, 0).unwrap();

    for is_cleared in [false, true] {
        let sent = Sent::default();
        let scale = drink_monitor::Scale(Cell::new(Ok(500.0)));
        let app_scale = FakeScale::default();
        let target = SettingsAccessorId::MonitoringTargetDaily;
        let settings = MemorySettings::with(&[(target, SettingValue::UInt(2000))]);
        let is_moved = Cell::new(false);

        run_in_steps(Duration::from_millis(5), async {
            let flash = RamFlash::with_size(former.storage_range.end);
            clean_start(&flash, midnight + TimeDelta::hours(10)).await;
            let mut log = HistoricalLogAccessor::new(former.clone());
            for n in 1..=RECORDS {
                let mode = MonitoringTargetPeriodOptions::Daily;
                let time = NaiveTime::default();
                let record = DrinkMonitorLogData::new(0.0, 0, mode, n as f32, time, 1.0);
                log.log_data(midnight + TimeDelta::minutes(n.into()), record)
                    .await;
                process_log_queues(&STORAGE).await;
            }

            let storage_task = async {
                let log = log_config();
                let moving = move_former_log(&STORAGE, &former, &log);
                with_pauses(&Cell::new(200), moving).await.unwrap();
                is_moved.set(true);
                loop {
                    wait_ms(200).await;
                    process_log_queues(&STORAGE).await;
                }
            };
            let script = async |application: Application<'_>| {
                wait_ms(1000).await;
                application.seen().await;
                for n in 0..100 {
                    let input = INPUTS[n % INPUTS.len()];
                    application.input(input);
                    wait_ms(30).await;
                    let seen = application.seen().await;
                    assert!(
                        seen.contains(&Message::HmiInput(input)),
                        "input {n} is lost"
                    );
                }
                application.go_to(State::Settings).await;

                // More changes than the settings channel holds
                (&settings)
                    .save_setting(target, SettingValue::UInt(3000))
                    .await
                    .unwrap();
                let layout = SettingsAccessorId::MonitoringDisplayIndex;
                let changes = [(target, SettingValue::UInt(3000))]
                    .into_iter()
                    .chain((0..15).map(|n| (layout, SettingValue::SmallUInt(n))));
                for (setting_id, value) in changes {
                    let change = SettingsMessage::Change(SettingData { setting_id, value });
                    SETTINGS_CHANNEL
                        .immediate_publisher()
                        .publish_immediate(change);
                    wait_ms(20).await;
                }
                if is_cleared {
                    let clear = ConfirmationId::ClearHistoricalConsumptionLog;
                    application.go_to(State::ConfirmationScreen(clear)).await;
                    application.request(Request::ClearHistoricalConsumptionLog());
                    application.request(Request::ChangeState(State::Settings));
                    let settings_open = Message::ApplicationStateUpdate(State::Settings);
                    assert!(application.seen().await.contains(&settings_open));
                }
                assert!(!is_moved.get(), "the move was over too soon");

                while !is_moved.get() {
                    wait_ms(100).await;
                }
                wait_ms(5000).await;
                let updates = sent.take();
                let total = if is_cleared { 0.0 } else { RECORDS as f32 };
                assert_last(&updates, Update::TotalConsumed(total));
                assert_last(&updates, Update::TargetConsumption(3000.0));
                let old_total = Update::TotalConsumed(RECORDS as f32);
                assert_eq!(updates.contains(&old_total), !is_cleared);
                assert_last(&updates, Update::LastHourConsumptionRate(0.0));
                let mut count = 0;
                let count_drinks = async |record: &LogRecord| {
                    let entry = RetrievedLogEntry::from_buffer(record.buffer()).unwrap();
                    let entry = DrinkMonitorLogData::from_bytes(&entry.data).unwrap();
                    count += u32::from(entry.get_last_consumption() > 0.0);
                    ControlFlow::Continue(())
                };
                let mut storage = STORAGE.lock().await;
                storage.read_log(&log_config(), count_drinks).await.unwrap();
                assert_eq!(count, if is_cleared { 0 } else { RECORDS });
            };
            let script = run_application(
                &drink_monitor::APPLICATION,
                &drink_monitor::UPDATES,
                &app_scale,
                script,
            );
            run_monitor_with_storage(&scale, &settings, &sent, 0, storage_task, script).await;
        });
    }
}

#[test]
#[req("WGH-02")]
fn calibration_follows_its_steps() {
    let scale = FakeScale::default();
    with_application(&scale, async |application, _| {
        application.go_to(State::Settings).await;
        assert_eq!(
            application.go_to(State::Calibration).await,
            [step(Step::Tare)]
        );
        // Only a press moves on. Input is not passed to the screen
        for input in [TURN, TURN_BACK, RELEASE] {
            application.input(input);
        }
        application.request(Request::ChangeState(State::Settings));
        wait_ms(5000).await;
        assert_eq!(application.seen().await, []);
        assert_eq!(*scale.calls.borrow(), [""; 0]);

        application.input(PRESS);
        assert_eq!(application.seen().await, [step(Step::Wait)]);
        wait_ms(2 * SCALE_STEP_MS).await;
        assert_eq!(application.seen().await, [step(Step::Calibration(500))]);
        assert_eq!(*scale.calls.borrow(), ["stabilise", "tare"]);

        for input in [TURN, TURN_BACK, RELEASE] {
            application.input(input);
        }
        wait_ms(5000).await;
        assert_eq!(application.seen().await, []);

        application.input(PRESS);
        assert_eq!(application.seen().await, [step(Step::Wait)]);
        wait_ms(SCALE_STEP_MS).await;
        assert_eq!(application.seen().await, [step(Step::CalibrationDone)]);
        assert_eq!(
            *scale.calls.borrow(),
            ["stabilise", "tare", "calibrate 500"]
        );
    });
}

#[test]
#[req("WGH-02")]
fn calibration_returns_to_settings_after_2_seconds() {
    with_application(&FakeScale::default(), async |application, _| {
        application.go_to(State::Settings).await;
        application.go_to(State::Calibration).await;
        application.input(PRESS);
        wait_ms(2 * SCALE_STEP_MS + 100).await;
        application.input(PRESS);
        wait_ms(SCALE_STEP_MS + 100).await;
        let done = application.seen().await;
        assert_eq!(done.last(), Some(&step(Step::CalibrationDone)));

        // A press while "Calibration complete" is shown does not reach the menu
        application.input(PRESS);
        wait_ms(1700).await;
        assert_eq!(application.seen().await, []);
        wait_ms(300).await;
        assert_eq!(
            application.seen().await,
            [Message::ApplicationStateUpdate(State::Settings)]
        );
    });
}

#[test]
#[req("WGH-02")]
fn a_press_during_please_wait_does_not_confirm_the_mass() {
    let scale = FakeScale::default();
    with_application(&scale, async |application, _| {
        application.go_to(State::Calibration).await;
        application.input(PRESS);
        wait_ms(SCALE_STEP_MS / 2).await;
        application.input(PRESS);
        wait_ms(5 * SCALE_STEP_MS).await;
        assert_eq!(*scale.calls.borrow(), ["stabilise", "tare"]);

        // A press once the mass is asked for does
        application.input(PRESS);
        wait_ms(SCALE_STEP_MS).await;
        assert_eq!(scale.calls.borrow().last().unwrap(), "calibrate 500");
    });
}

#[test]
#[req("WGH-05")]
fn a_failure_at_any_step_of_calibration_shows_an_error() {
    for (presses, fails_at) in [(1, "stabilise"), (1, "tare"), (2, "calibrate 500")] {
        let scale = FakeScale {
            fails_at: Some(fails_at),
            ..Default::default()
        };
        with_application(&scale, async |application, _| {
            ERROR_LOG.clear();
            application.go_to(State::Settings).await;
            application.go_to(State::Calibration).await;
            for _ in 0..presses {
                application.input(PRESS);
                wait_ms(2 * SCALE_STEP_MS + 100).await;
            }
            let error = State::ErrorScreenWithMessage("Scale calibration failed");
            let seen = application.seen().await;
            assert_eq!(seen.last(), Some(&Message::ApplicationStateUpdate(error)));
            assert_eq!(scale.calls.borrow().last().unwrap(), fails_at);
            assert_eq!(logged_errors(), [ErrorKind::CalibrationFailed]);

            // Only a restart leaves the error screen
            for input in INPUTS {
                application.input(input);
            }
            application.request(Request::ChangeState(State::Settings));
            wait_ms(5000).await;
            assert_eq!(application.seen().await, []);
        });
    }
}

fn logged_errors() -> Vec<ErrorKind> {
    let errors = ERROR_LOG.with(|log| log.newest_first().collect::<Vec<_>>());
    errors.iter().map(|error| error.kind.unwrap()).collect()
}

#[test]
#[req("NVM-08")]
fn the_error_log_is_cleared_only_from_the_screen_that_asks_first() {
    with_application(&FakeScale::default(), async |application, _| {
        ERROR_LOG.clear();
        ERROR_LOG.happen(ErrorKind::SettingNotSaved);
        for state in [
            State::Settings,
            State::ErrorLog,
            State::Settings,
            State::ConfirmationScreen(ConfirmationId::ClearHistoricalConsumptionLog),
        ] {
            application.go_to(state).await;
            // Only what the screen itself asks for
            if matches!(state, State::Settings | State::ErrorLog) {
                application.request(Request::ClearErrorLog);
                assert_eq!(application.seen().await, []);
            }
            assert_eq!(logged_errors(), [ErrorKind::SettingNotSaved], "{state:?}");
        }
        application.go_to(State::Settings).await;
        let confirm = State::ConfirmationScreen(ConfirmationId::ClearErrorLog);
        application.go_to(confirm).await;
        assert_eq!(logged_errors(), [ErrorKind::SettingNotSaved]);
        application.request(Request::ClearErrorLog);
        application.request(Request::ChangeState(State::Settings));
        assert_eq!(
            application.seen().await,
            [Message::ApplicationStateUpdate(State::Settings)]
        );
        assert_eq!(logged_errors(), []);
    });
}

#[test]
#[req("BOOT-09")]
fn update_mode_is_started_only_from_the_screen_that_asks_first() {
    with_application(&FakeScale::default(), async |application, _| {
        application.request(Request::StartUpdateMode);
        assert_eq!(application.seen().await, []);
        let confirm = State::ConfirmationScreen(ConfirmationId::StartUpdateMode);
        for screen in SCREENS.into_iter().filter(|screen| *screen != confirm) {
            application.go_to(State::Settings).await;
            application.request(Request::StartUpdateMode);
            application.go_to(screen).await;
            application.request(Request::StartUpdateMode);
            assert_eq!(application.seen().await, []);
            assert!(!UPDATE_MODE_REQUEST.signaled(), "{screen:?}");
        }

        // "No" only goes back
        application.go_to(State::Settings).await;
        application.go_to(confirm).await;
        application.go_to(State::Settings).await;
        assert!(!UPDATE_MODE_REQUEST.signaled());

        application.go_to(confirm).await;
        application.request(Request::StartUpdateMode);
        application.go_to(State::Settings).await;
        assert!(UPDATE_MODE_REQUEST.signaled());
    });
}

#[test]
#[req("SYS-02")]
fn test_mode_shows_weights_and_input_until_a_2_second_hold() {
    with_application(&FakeScale::default(), async |application, _| {
        application.go_to(State::Settings).await;
        application.go_to(State::TestScreen).await;
        wait_ms(READING_MS).await;
        let weight = Message::ApplicationDataUpdate(Data::Weight(12.5));
        assert_eq!(application.seen().await, std::slice::from_ref(&weight));

        for hold_ms in [10, 1900] {
            for input in [TURN, TURN_BACK, PRESS] {
                application.input(input);
            }
            wait_ms(hold_ms).await;
            application.input(RELEASE);
            let mut seen = application.seen().await;
            seen.retain(|message| *message != weight);
            assert_eq!(seen, INPUTS.map(Message::HmiInput));
        }

        application.input(PRESS);
        wait_ms(2000).await;
        let mut seen = application.seen().await;
        seen.retain(|message| *message != weight);
        assert_eq!(seen, [Message::HmiInput(PRESS)]);
        application.input(RELEASE);
        assert_eq!(
            application.seen().await,
            [
                Message::HmiInput(RELEASE),
                Message::ApplicationStateUpdate(State::Settings)
            ]
        );
    });
}

#[test]
#[req("WGH-05", "SYS-02")]
fn a_scale_error_in_test_mode_is_shown() {
    let scale = FakeScale::default();
    with_application(&scale, async |application, _| {
        application.go_to(State::Settings).await;
        application.go_to(State::TestScreen).await;
        scale.readings_fail.set(true);
        wait_ms(READING_MS).await;
        let error = State::ErrorScreenWithMessage("Scale reading failed");
        assert_eq!(
            application.seen().await,
            [Message::ApplicationStateUpdate(error)]
        );
        application.request(Request::ChangeState(State::Settings));
        wait_ms(5000).await;
        assert_eq!(application.seen().await, []);
    });
}

#[test]
#[req("WGH-05", "SYS-02")]
fn an_old_scale_error_does_not_stop_test_mode() {
    let scale = FakeScale::default();
    with_application(&scale, async |application, _| {
        application.go_to(State::Settings).await;
        scale.has_old_error.set(true);
        application.go_to(State::TestScreen).await;
        wait_ms(READING_MS).await;
        let weight = Message::ApplicationDataUpdate(Data::Weight(12.5));
        assert_eq!(application.seen().await, [weight]);
    });
}
