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

//! The drink monitor with a fake scale and flash, ready to run a script against.
//!
//! It uses `static`s. A test program with more than one test must begin each with `clean_start`.

use super::{LOG_RANGE, MemorySettings, RamFlash, SETTINGS_RANGE, SharedStorage, Storage, wait_ms};
use chrono::NaiveDateTime;
use embassy_futures::join::join;
use embassy_futures::select::select3;
use embassy_sync::pubsub::PubSubChannel;
use smartcoaster_core::application::messaging::ApplicationChannel;
use smartcoaster_core::drink_monitor::drink_monitoring::DrinkMonitoring;
use smartcoaster_core::drink_monitor::messaging::{
    DrinkMonitorChannel, DrinkMonitoringUpdate as Update, MonitoringStateSubstates as Substate,
};
use smartcoaster_core::rtc::signal::RTC_TIME_UPDATE;
use smartcoaster_core::storage::historical::accessor::HistoricalLogAccessor;
use smartcoaster_core::storage::historical::manager::process_log_queues;
use smartcoaster_core::storage::settings::SettingsAccessor;
use smartcoaster_core::storage::storage_manager::StoredLogConfig;
use smartcoaster_core::weight::WeighingSystem;
use std::cell::{Cell, RefCell};

pub static STORAGE: SharedStorage = SharedStorage::new(Storage::new());
pub static UPDATES: DrinkMonitorChannel = PubSubChannel::new();
pub static APPLICATION: ApplicationChannel = PubSubChannel::new();

/// Longer than the monitor needs to notice a change and wait for a stable weight
pub const NOTICED_MS: u64 = 2000;

/// Gives the weight in grams that is on it, or an error
pub struct Scale(pub Cell<Result<f32, ()>>);

impl WeighingSystem for &Scale {
    type Error = ();

    async fn stabilize_measurements(&mut self) -> Result<(), ()> {
        unimplemented!("not used by the drink monitor")
    }

    async fn tare(&mut self) -> Result<(), ()> {
        unimplemented!("not used by the drink monitor")
    }

    async fn calibrate(&mut self, _: f32) -> Result<(), ()> {
        unimplemented!("not used by the drink monitor")
    }

    async fn get_instantaneous_weight_grams(&mut self) -> Result<f32, ()> {
        unimplemented!("not used by the drink monitor")
    }

    async fn get_reading(&mut self) -> Result<f32, ()> {
        self.0.get()
    }
}

pub fn log_config() -> StoredLogConfig {
    StoredLogConfig {
        storage_range: LOG_RANGE,
        allow_overwrite_old: true,
    }
}

/// The updates sent since the last time this was called
#[derive(Default)]
pub struct Sent(pub RefCell<Vec<Update>>);

impl Sent {
    pub fn take(&self) -> Vec<Update> {
        self.0.take()
    }
}

pub fn substates(updates: &[Update]) -> Vec<Substate> {
    let states = updates.iter().filter_map(|update| match update {
        Update::UpdateMonitoringSubstate(state) => Some(*state),
        _ => None,
    });
    states.collect()
}

#[track_caller]
pub fn assert_last(updates: &[Update], expected: Update) {
    let kind = core::mem::discriminant(&expected);
    let last = updates
        .iter()
        .rfind(|update| core::mem::discriminant(*update) == kind);
    assert_eq!(last, Some(&expected), "in {updates:?}");
}

/// Starts as after a power cycle: only what is in `flash` is kept. Drops anything a previous test left behind.
///
/// Call it inside `run_slowly` or `run_in_steps`, so that no other test is running. The channels need nothing, because
/// they drop a message once nothing is subscribed that has yet to read it.
pub async fn clean_start(flash: &RamFlash, now: NaiveDateTime) {
    let discarded = RamFlash::new();
    STORAGE
        .lock()
        .await
        .initialise(discarded, SETTINGS_RANGE)
        .await;
    process_log_queues(&STORAGE).await;
    STORAGE
        .lock()
        .await
        .initialise(flash.clone(), SETTINGS_RANGE)
        .await;
    RTC_TIME_UPDATE.sender().send(now);
}

/// Runs the drink monitor, with the storage task, until the script ends. The storage must be initialised first.
pub async fn run_monitor(
    scale: &Scale,
    settings: &MemorySettings,
    sent: &Sent,
    script: impl Future<Output = ()>,
) {
    run_monitor_with_reader(scale, settings, sent, 0, script).await;
}

/// Like `run_monitor`, but the updates are read one at a time, with a pause after each.
pub async fn run_monitor_with_reader(
    scale: &Scale,
    settings: &MemorySettings,
    sent: &Sent,
    pause_ms: u64,
    script: impl Future<Output = ()>,
) {
    let storage_task = async {
        loop {
            wait_ms(200).await;
            process_log_queues(&STORAGE).await;
        }
    };
    run_monitor_with_storage(scale, settings, sent, pause_ms, storage_task, script).await;
}

/// Like `run_monitor_with_reader`, with any settings and a storage task of the test's own.
pub async fn run_monitor_with_storage(
    scale: &Scale,
    settings: impl SettingsAccessor,
    sent: &Sent,
    pause_ms: u64,
    storage_task: impl Future<Output = ()>,
    script: impl Future<Output = ()>,
) {
    let log = HistoricalLogAccessor::new(log_config());
    let mut monitor = DrinkMonitoring::new(UPDATES.publisher().unwrap(), scale, log);
    let run = monitor.run(APPLICATION.subscriber().unwrap(), settings);
    let mut subscriber = UPDATES.subscriber().unwrap();
    let receiver = async {
        loop {
            let update = subscriber.next_message_pure().await;
            sent.0.borrow_mut().push(update);
            if pause_ms > 0 {
                wait_ms(pause_ms).await;
            }
        }
    };
    select3(script, run, join(storage_task, receiver)).await;
}
