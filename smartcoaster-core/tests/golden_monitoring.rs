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

//! UI-MON: every monitoring layout matches its reference image. DSP-01, DSP-03 to DSP-07, DSP-09, DSP-17.
//! The diagnostic layout is checked too. The encoder cannot select it.

mod common;

use common::golden::Golden;
use common::screens::{BUILD_INFO, Screens, with_screens};
use common::{MemorySettings, run};
use smartcoaster_core::application::application_state::ApplicationState;
use smartcoaster_core::application::messaging::ApplicationData;
use smartcoaster_core::drink_monitor::messaging::DrinkMonitoringUpdate::{
    self, Consumption, DayAverageHourlyConsumptionRate, LastHour, LastHourConsumptionRate,
    ScaleWarning, TargetConsumption, TargetMode, TargetRate, TotalConsumed,
    UpdateMonitoringSubstate,
};
use smartcoaster_core::drink_monitor::messaging::MonitoringStateSubstates::{
    Error, VesselPlaced, VesselRemoved,
};
use smartcoaster_core::hmi::screens::settings_menu::monitoring_options::MonitoringTargetPeriodOptions::{
    Daily, Hourly,
};
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessor, SettingsAccessorId};
use smartcoaster_test_macros::req;

const LAYOUTS: [&str; 5] = ["1", "2", "3", "4", "5"];

/// The stored number of the diagnostic layout
const DIAGNOSTIC_LAYOUT: u8 = 5;

/// What the drink monitor reports.
struct Figures {
    average: f32,
    last_hour: f32,
    target_rate: f32,
    total: f32,
    daily_target: f32,
}

const TYPICAL: Figures = Figures {
    average: 142.0,
    last_hour: 120.0,
    target_rate: 255.0,
    total: 850.0,
    daily_target: 2000.0,
};

const ZERO: Figures = Figures {
    average: 0.0,
    last_hour: 0.0,
    target_rate: 0.0,
    total: 0.0,
    daily_target: 0.0,
};

/// The most digits that each value can have
const MAXIMUM: Figures = Figures {
    average: 10000.0,
    last_hour: 10000.0,
    target_rate: 10000.0,
    total: 10000.0,
    daily_target: 10000.0,
};

/// The largest amount left to drink
const NOTHING_DRUNK: Figures = Figures {
    average: 0.0,
    last_hour: 0.0,
    target_rate: 10000.0,
    total: 0.0,
    daily_target: 10000.0,
};

const OVER_TARGET: Figures = Figures {
    average: 310.0,
    last_hour: 400.0,
    target_rate: 0.0,
    total: 2600.0,
    daily_target: 2000.0,
};

async fn report(screens: &Screens, update: DrinkMonitoringUpdate) {
    screens
        .data(ApplicationData::MonitoringUpdate(update))
        .await;
}

async fn report_figures(screens: &Screens, figures: &Figures) {
    report(screens, DayAverageHourlyConsumptionRate(figures.average)).await;
    report(screens, LastHourConsumptionRate(figures.last_hour)).await;
    report(screens, TargetRate(figures.target_rate)).await;
    report(screens, TotalConsumed(figures.total)).await;
    report(screens, TargetConsumption(figures.daily_target)).await;
}

/// Turns through the layouts, ending at the first again.
async fn add_layouts(golden: &mut Golden, screens: &Screens, name: &str) {
    for layout in LAYOUTS {
        golden.add(format!("layout-{layout}-{name}"), &screens.frame().await);
        screens.input("+").await;
    }
}

#[test]
#[req(
    "DSP-01", "DSP-03", "DSP-04", "DSP-05", "DSP-06", "DSP-07", "DSP-09", "DSP-17"
)]
fn monitoring_screens_match_their_references() {
    let mut golden = Golden::new("monitoring");
    with_screens(&MemorySettings::default(), BUILD_INFO, async |screens| {
        screens.state(ApplicationState::Monitoring).await;
        golden.add("waiting", &screens.frame().await);

        report(&screens, UpdateMonitoringSubstate(VesselPlaced)).await;
        for (name, figures) in [
            ("zero", ZERO),
            ("maximum", MAXIMUM),
            ("nothing-drunk", NOTHING_DRUNK),
            ("over-target", OVER_TARGET),
            ("typical", TYPICAL),
        ] {
            report_figures(&screens, &figures).await;
            add_layouts(&mut golden, &screens, name).await;
        }

        report(&screens, UpdateMonitoringSubstate(VesselRemoved)).await;
        add_layouts(&mut golden, &screens, "vessel-removed").await;
        report(&screens, UpdateMonitoringSubstate(VesselPlaced)).await;

        report(&screens, LastHour(true)).await;
        add_layouts(&mut golden, &screens, "final-hour").await;
        report(&screens, LastHour(false)).await;

        report(&screens, TargetMode(Hourly)).await;
        add_layouts(&mut golden, &screens, "hourly").await;
        report(&screens, TargetMode(Daily)).await;

        // Until a vessel is placed normally, also once the message has gone
        report(&screens, ScaleWarning(true)).await;
        add_layouts(&mut golden, &screens, "scale-warning").await;
        let error = Error("Scale reading failed. Restart device");
        report(&screens, UpdateMonitoringSubstate(error)).await;
        golden.add("scale-error", &screens.frame().await);
    });

    let settings = MemorySettings::default();
    let layout = SettingValue::SmallUInt(DIAGNOSTIC_LAYOUT);
    run((&settings).save_setting(SettingsAccessorId::MonitoringDisplayIndex, layout)).unwrap();
    with_screens(&settings, BUILD_INFO, async |screens| {
        screens.state(ApplicationState::Monitoring).await;
        report(&screens, UpdateMonitoringSubstate(VesselPlaced)).await;
        report_figures(&screens, &TYPICAL).await;
        report(&screens, Consumption(50.0)).await;
        golden.add("layout-diagnostic-typical", &screens.frame().await);
    });
    golden.check();
}
