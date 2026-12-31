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

//! The display on the monitoring screen: new figures do not keep it on, but moving a vessel does. DSP-10.
//!
//! One test only, because the time is shared through a `static`.

mod common;

use common::display::{APPLICATION, Panel, display_manager};
use common::{MemorySettings, run_in_steps, wait_ms};
use embassy_futures::select::select;
use embassy_time::Duration;
use smartcoaster_core::application::application_state::ApplicationState;
use smartcoaster_core::application::messaging::{ApplicationData, ApplicationMessage};
use smartcoaster_core::drink_monitor::messaging::{
    DrinkMonitoringUpdate, MonitoringStateSubstates,
};
use smartcoaster_core::hmi::screens::settings_menu::monitoring_options::MonitoringTargetPeriodOptions;
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_test_macros::req;

const TIMEOUT_MINUTES: u8 = 5;

async fn send(update: DrinkMonitoringUpdate) {
    let data = ApplicationData::MonitoringUpdate(update);
    let message = ApplicationMessage::ApplicationDataUpdate(data);
    APPLICATION.publisher().unwrap().publish(message).await;
}

async fn show(state: ApplicationState) {
    let message = ApplicationMessage::ApplicationStateUpdate(state);
    APPLICATION.publisher().unwrap().publish(message).await;
}

/// Lets a minute pass, and then sends every kind of figure, as the drink monitor does.
async fn a_minute_with_new_figures() {
    wait_ms(59_000).await;
    for update in [
        DrinkMonitoringUpdate::Consumption(150.0),
        DrinkMonitoringUpdate::DayAverageHourlyConsumptionRate(90.0),
        DrinkMonitoringUpdate::LastHourConsumptionRate(150.0),
        DrinkMonitoringUpdate::TargetRate(180.0),
        DrinkMonitoringUpdate::TotalConsumed(900.0),
        DrinkMonitoringUpdate::TargetConsumption(2000.0),
        DrinkMonitoringUpdate::TargetMode(MonitoringTargetPeriodOptions::Daily),
        DrinkMonitoringUpdate::LastHour(false),
    ] {
        send(update).await;
    }
    wait_ms(1000).await;
}

#[test]
#[req("DSP-10")]
fn only_a_vessel_change_or_a_failure_keeps_the_display_on() {
    let panel = Panel::default();
    let settings = &MemorySettings::with(&[(
        SettingsAccessorId::DisplayTimeoutMinutes,
        SettingValue::SmallUInt(TIMEOUT_MINUTES),
    )]);

    run_in_steps(Duration::from_millis(100), async {
        let mut manager = display_manager(&panel, &settings).await;
        select(manager.run(), async {
            show(ApplicationState::Monitoring).await;

            for substate in [
                MonitoringStateSubstates::VesselPlaced,
                MonitoringStateSubstates::VesselRemoved,
                MonitoringStateSubstates::VesselPlaced,
                MonitoringStateSubstates::Error("Scale reading failed. Restart device"),
            ] {
                send(DrinkMonitoringUpdate::UpdateMonitoringSubstate(substate)).await;
                wait_ms(1000).await;
                assert!(!panel.is_blank(), "not turned on by {substate:?}");

                for minute in 1..TIMEOUT_MINUTES {
                    a_minute_with_new_figures().await;
                    assert!(!panel.is_blank(), "off {minute} min after {substate:?}");
                }
                for _ in 0..3 {
                    a_minute_with_new_figures().await;
                    assert!(panel.is_blank(), "on too long after {substate:?}");
                }
            }

            // On another screen, a vessel does not turn the display on
            show(ApplicationState::Settings).await;
            wait_ms(1000).await;
            assert!(!panel.is_blank());
            wait_ms(u64::from(TIMEOUT_MINUTES) * 60_000).await;
            assert!(panel.is_blank());
            let placed = MonitoringStateSubstates::VesselPlaced;
            send(DrinkMonitoringUpdate::UpdateMonitoringSubstate(placed)).await;
            wait_ms(1000).await;
            assert!(panel.is_blank(), "turned on by a vessel in the settings");
        })
        .await;
    });
}
