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

//! Keeps what the application last told the display.

use crate::application::application_state::ApplicationState;
use crate::application::messaging::{
    ApplicationChannelSubscriber, ApplicationData, ApplicationMessage,
};
use crate::drink_monitor::messaging::{DrinkMonitoringUpdate, MonitoringStateSubstates};
use crate::hmi::screens::settings_menu::monitoring_options::MonitoringTargetPeriodOptions;
use core::cell::Cell;
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;

#[derive(Clone, Copy)]
pub struct Status {
    pub state: ApplicationState,
    pub substate: MonitoringStateSubstates,
    pub total: f32,
    pub day_rate: f32,
    pub last_hour: f32,
    pub target_rate: f32,
    pub target: f32,
    pub mode: MonitoringTargetPeriodOptions,
    /// Sent only in test mode
    pub weight: Option<f32>,
}

pub struct Observer(Mutex<CriticalSectionRawMutex, Cell<Status>>);

impl Observer {
    pub const fn new() -> Self {
        Self(Mutex::new(Cell::new(Status {
            state: ApplicationState::Startup,
            substate: MonitoringStateSubstates::WaitingForActivity,
            total: 0.0,
            day_rate: 0.0,
            last_hour: 0.0,
            target_rate: 0.0,
            target: 0.0,
            mode: MonitoringTargetPeriodOptions::Daily,
            weight: None,
        })))
    }

    pub fn status(&self) -> Status {
        self.0.lock(Cell::get)
    }

    /// Runs for ever. It must not be held up, because it would hold up the application.
    pub async fn run(&self, mut application: ApplicationChannelSubscriber<'_>) -> ! {
        loop {
            let message = application.next_message_pure().await;
            let mut status = self.status();
            status.update(message);
            self.0.lock(|cell| cell.set(status));
        }
    }
}

impl Default for Observer {
    fn default() -> Self {
        Self::new()
    }
}

impl Status {
    fn update(&mut self, message: ApplicationMessage) {
        match message {
            ApplicationMessage::ApplicationStateUpdate(state) => {
                self.state = state;
                self.weight = None;
            }
            ApplicationMessage::ApplicationDataUpdate(ApplicationData::Weight(weight)) => {
                self.weight = Some(weight);
            }
            ApplicationMessage::ApplicationDataUpdate(ApplicationData::MonitoringUpdate(
                update,
            )) => match update {
                DrinkMonitoringUpdate::TotalConsumed(total) => self.total = total,
                DrinkMonitoringUpdate::DayAverageHourlyConsumptionRate(rate) => {
                    self.day_rate = rate;
                }
                DrinkMonitoringUpdate::LastHourConsumptionRate(rate) => self.last_hour = rate,
                DrinkMonitoringUpdate::TargetRate(rate) => self.target_rate = rate,
                DrinkMonitoringUpdate::TargetConsumption(target) => self.target = target,
                DrinkMonitoringUpdate::TargetMode(mode) => self.mode = mode,
                DrinkMonitoringUpdate::UpdateMonitoringSubstate(state) => self.substate = state,
                DrinkMonitoringUpdate::Consumption(_)
                | DrinkMonitoringUpdate::LastHour(_)
                | DrinkMonitoringUpdate::ScaleWarning(_) => {}
            },
            _ => {}
        }
    }
}
