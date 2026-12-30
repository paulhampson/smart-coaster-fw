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

//! CT-APP, in part: turning the encoder on the monitoring screen while the storage task is busy. DSP-02, DSP-08.
//!
//! One test only, because the settings and the display use `static`s.

mod common;

use common::display::{APPLICATION, Panel, display_manager};
use common::{
    RamFlash, SETTINGS_RANGE, SharedStorage, Storage, run_slowly, storage_after_restart, wait_ms,
};
use embassy_futures::select::{Either, select};
use smartcoaster_core::application::application_state::ApplicationState;
use smartcoaster_core::application::messaging::{ApplicationData, ApplicationMessage};
use smartcoaster_core::drink_monitor::messaging::{
    DrinkMonitoringUpdate, MonitoringStateSubstates,
};
use smartcoaster_core::hmi::messaging::HmiMessage;
use smartcoaster_core::hmi::rotary_encoder::Direction;
use smartcoaster_core::storage::settings::SettingValue;
use smartcoaster_core::storage::settings::accessor::{
    FlashSettingsAccessor, initialise_settings, process_save_queue,
};
use smartcoaster_core::storage::storage_manager::StorageManager;
use smartcoaster_test_macros::req;

static STORAGE: SharedStorage = SharedStorage::new(Storage::new());

const LAYOUT_KEY: u16 = 10;
/// Longer than the time between two redraws
const REDRAW_MS: u64 = 250;

async fn send(message: ApplicationMessage) {
    // Dropped after each message, because the channel allows one publisher
    let application = APPLICATION.publisher().unwrap();
    application.publish(message).await;
}

async fn turn(steps: usize) {
    for _ in 0..steps {
        let step = HmiMessage::EncoderUpdate(Direction::Clockwise);
        send(ApplicationMessage::HmiInput(step)).await;
        wait_ms(10).await;
    }
    wait_ms(REDRAW_MS).await;
}

async fn show(state: ApplicationState) {
    send(ApplicationMessage::ApplicationStateUpdate(state)).await;
    wait_ms(REDRAW_MS).await;
}

/// The layout that the coaster would show after a restart.
async fn stored_layout(flash: &RamFlash) -> Option<SettingValue> {
    let mut restarted = storage_after_restart(flash).await;
    restarted.read_key_value_pair(LAYOUT_KEY).await.unwrap()
}

#[test]
#[req("DSP-02", "DSP-08")]
fn every_step_counts_while_the_storage_is_busy() {
    let panel = Panel::default();
    run_slowly(async {
        let flash = RamFlash::new();
        let mut storage = STORAGE.lock().await;
        storage.initialise(flash.clone(), SETTINGS_RANGE).await;
        drop(storage);
        initialise_settings(&STORAGE).await;
        let settings = FlashSettingsAccessor::new(&STORAGE);
        let mut manager = display_manager(&panel, &settings).await;

        let script = async {
            show(ApplicationState::Monitoring).await;
            let placed = MonitoringStateSubstates::VesselPlaced;
            let placed = DrinkMonitoringUpdate::UpdateMonitoringSubstate(placed);
            let placed = ApplicationData::MonitoringUpdate(placed);
            send(ApplicationMessage::ApplicationDataUpdate(placed)).await;
            wait_ms(REDRAW_MS).await;

            let mut layouts = Vec::new();
            for _ in 0..5 {
                layouts.push(panel.frame());
                turn(1).await;
                process_save_queue(&STORAGE).await;
            }

            // The storage task does nothing from here, as when it reads the log. The settings queue has room for four
            turn(8).await;
            assert!(panel.frame() == layouts[3], "not on the fourth layout");
            process_save_queue(&STORAGE).await;
            wait_ms(REDRAW_MS).await;
            process_save_queue(&STORAGE).await;
            let fourth = Some(SettingValue::SmallUInt(3));
            assert_eq!(stored_layout(&flash).await, fourth);

            // The choice is also kept if the user goes to another screen before there is room
            turn(8).await;
            show(ApplicationState::Settings).await;
            process_save_queue(&STORAGE).await;
            wait_ms(REDRAW_MS).await;
            process_save_queue(&STORAGE).await;
            let second = Some(SettingValue::SmallUInt(1));
            assert_eq!(stored_layout(&flash).await, second);
            show(ApplicationState::Monitoring).await;
            assert!(panel.frame() == layouts[1], "not on the second layout");
        };
        assert!(matches!(
            select(manager.run(), script).await,
            Either::Second(())
        ));
    });
}
