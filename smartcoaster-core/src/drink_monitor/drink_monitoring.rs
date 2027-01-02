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

use crate::application::application_state::ApplicationState;
use crate::application::messaging::{ApplicationChannelSubscriber, ApplicationMessage};
use crate::drink_monitor::calculations::{
    day_average_rate, drink_volume, hours_left, is_from_wrong_date, last_hour_start, required_rate,
    start_of_day, total_for_today, total_with_record,
};
use crate::drink_monitor::log_data::DrinkMonitorLogData;
use crate::drink_monitor::messaging::{
    DrinkMonitorChannelPublisher, DrinkMonitoringUpdate, MonitoringStateSubstates,
};
use crate::hmi::screens::settings_menu::monitoring_options::MonitoringTargetPeriodOptions;
use crate::logging::{Debug2Format, debug, error, info, trace, warn};
use crate::rtc::accessor::RtcAccessor;
use crate::storage::historical::accessor::HistoricalLogAccessor;
use crate::storage::historical::messaging::{HistoricalLogChannel, HistoricalLogMessage};
use crate::storage::historical::{LogEncodeDecode, RetrievedLogEntry};
use crate::storage::settings::monitor::FlashSettingsMonitor;
use crate::storage::settings::{
    DEFAULT_DAILY_TARGET_TIME, DEFAULT_EMPTY_COASTER_LIMIT, SettingValue, SettingsAccessor,
    SettingsAccessorId,
};
use crate::weight::WeighingSystem;
use chrono::{NaiveDateTime, NaiveTime};
use embassy_futures::select::{Either, Either4, select, select4};
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use embassy_sync::pubsub::{PubSubChannel, WaitResult};
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Ticker};
use heapless::HistoryBuffer;
use micromath::F32Ext;

static LOG_READ_CHANNEL: HistoricalLogChannel = PubSubChannel::new();

pub struct DrinkMonitoring<WS> {
    weighing_system: WS,
    drink_monitor_publisher: DrinkMonitorChannelPublisher<'static>,
    hourly_consumption_target: f32,
    daily_consumption_target: u32,
    target_mode: MonitoringTargetPeriodOptions,
    rtc_accessor: RtcAccessor,
    monitoring_start_time: NaiveDateTime,
    total_consumption: f32,
    daily_consumption_target_time: NaiveTime,
    monitoring_log: HistoricalLogAccessor,
    last_hour_consumption: f32,
    /// The last reading failed, and the user has been told
    scale_failed: bool,
    /// The scale has failed since the last stable weight, so a vessel may have been moved unseen
    failed_since_stable: bool,
    /// The user is being shown that the scale has failed
    scale_warning: bool,
}

struct ScaleFailed;

/// What the application asks of the drink monitor. A request waits here until it is carried out, and counts once however
/// often it came in before that.
struct Requests {
    clear_history: Signal<NoopRawMutex, ()>,
    /// The monitoring screen has opened, and the display and LEDs need the latest figures
    send_figures: Signal<NoopRawMutex, ()>,
}

impl Requests {
    fn new() -> Self {
        Self {
            clear_history: Signal::new(),
            send_figures: Signal::new(),
        }
    }

    /// Reads the application channel for as long as the drink monitor runs. Nothing may hold this up, because a full
    /// channel stops the button and encoder.
    async fn receive(&self, mut application: ApplicationChannelSubscriber<'_>) {
        loop {
            match application.next_message().await {
                WaitResult::Lagged(missed) => warn!("Missed {} messages", missed),
                WaitResult::Message(ApplicationMessage::ClearHistoricalConsumptionLog) => {
                    self.clear_history.signal(());
                }
                WaitResult::Message(ApplicationMessage::ApplicationStateUpdate(
                    ApplicationState::Monitoring,
                )) => self.send_figures.signal(()),
                WaitResult::Message(_) => {}
            }
        }
    }
}

async fn stored_empty_limit(settings: &impl SettingsAccessor) -> u32 {
    let limit = settings
        .get_setting(SettingsAccessorId::EmptyCoasterLimitGrams)
        .await;
    match limit {
        Some(SettingValue::UInt(grams)) => grams,
        _ => DEFAULT_EMPTY_COASTER_LIMIT,
    }
}

/// The drink in a log entry, or `None` if the entry is damaged. The rest of the log still counts.
fn drink_record(entry: &RetrievedLogEntry) -> Option<DrinkMonitorLogData> {
    let record = DrinkMonitorLogData::from_bytes(&entry.data);
    if record.is_err() {
        warn!(
            "Leaving out a damaged log entry of {}",
            Debug2Format(&entry.timestamp)
        );
    }
    record.ok()
}

impl<WS> DrinkMonitoring<WS>
where
    WS: WeighingSystem,
{
    const STABILISED_WEIGHT_MAX_DELTA: f32 = 5.0;

    pub fn new(
        drink_monitor_publisher: DrinkMonitorChannelPublisher<'static>,
        weighing_system: WS,
        monitoring_log: HistoricalLogAccessor,
    ) -> Self {
        let mut rtc_accessor =
            RtcAccessor::new().unwrap_or_else(|_| panic!("Failed to get RTC accessor"));
        Self {
            drink_monitor_publisher,
            weighing_system,
            hourly_consumption_target: 0.0,
            daily_consumption_target: 0,
            target_mode: MonitoringTargetPeriodOptions::Hourly,
            monitoring_start_time: start_of_day(rtc_accessor.get_date_time()),
            rtc_accessor,
            total_consumption: 0.0,
            daily_consumption_target_time: DEFAULT_DAILY_TARGET_TIME,
            monitoring_log,
            last_hour_consumption: 0.0,
            scale_failed: false,
            failed_since_stable: false,
            scale_warning: false,
        }
    }

    async fn send_monitoring_update(&mut self, d: DrinkMonitoringUpdate) {
        trace!("Sending {}", Debug2Format(&d));
        trace!(
            "Space in queue - {}",
            self.drink_monitor_publisher.free_capacity()
        );
        self.drink_monitor_publisher.publish(d).await;
    }

    /// Tells the user when the scale fails, but only once until it works again.
    async fn get_weight_reading(&mut self) -> Result<f32, ScaleFailed> {
        if let Ok(weight) = self.weighing_system.get_reading().await {
            self.scale_failed = false;
            return Ok(weight);
        }
        self.failed_since_stable = true;
        if !self.scale_failed {
            let message = "Scale reading failed. Restart device";
            error!("{}", message);
            self.update_monitoring_substate(MonitoringStateSubstates::Error(message))
                .await;
            self.set_scale_warning(true).await;
            self.scale_failed = true;
        }
        Err(ScaleFailed)
    }

    async fn set_scale_warning(&mut self, on: bool) {
        if self.scale_warning != on {
            self.send_monitoring_update(DrinkMonitoringUpdate::ScaleWarning(on))
                .await;
            self.scale_warning = on;
        }
    }

    /// Waits for a reading that differs from the one before, or for any reading if there is none before. Keeps trying
    /// while the scale fails, and returns once it works again.
    ///
    /// A request, a changed setting or a regular update cancels this, and it is then called again. The caller keeps the last
    /// reading, so that a change in between is not missed.
    async fn wait_for_weight_activity(&mut self, last_reading: &mut Option<f32>) {
        const MINIMUM_DELTA_FOR_ACTIVITY: f32 = 10.0;
        let mut weight_reading_tick = Ticker::every(Duration::from_hz(5));
        loop {
            if let Ok(reading) = self.get_weight_reading().await {
                let is_activity = last_reading
                    .is_none_or(|last| (reading - last).abs() > MINIMUM_DELTA_FOR_ACTIVITY);
                *last_reading = Some(reading);
                if is_activity {
                    return;
                }
            } else {
                *last_reading = None;
            }
            weight_reading_tick.next().await;
        }
    }

    async fn get_stabilised_weight(&mut self) -> Result<f32, ScaleFailed> {
        const BUFFER_SIZE: usize = 4;
        let mut readings = HistoryBuffer::<_, BUFFER_SIZE>::new();
        let mut reading_tick = Ticker::every(Duration::from_hz(10));
        loop {
            reading_tick.next().await;
            readings.write(self.get_weight_reading().await?);
            if readings.len() == BUFFER_SIZE {
                let min_reading: f32 = *readings
                    .as_slice()
                    .iter()
                    .reduce(|a, b| if a < b { a } else { b })
                    .unwrap();
                let max_reading: f32 = *readings
                    .as_slice()
                    .iter()
                    .reduce(|a, b| if a > b { a } else { b })
                    .unwrap();
                let reading_delta = max_reading - min_reading;
                if reading_delta < Self::STABILISED_WEIGHT_MAX_DELTA {
                    return Ok(readings.as_slice().iter().sum::<f32>() / readings.len() as f32);
                }
            }
        }
    }

    async fn update_monitoring_substate(&mut self, state: MonitoringStateSubstates) {
        self.drink_monitor_publisher
            .publish(DrinkMonitoringUpdate::UpdateMonitoringSubstate(state))
            .await;
    }

    /// Sets the total to 0 and sends it, if the date has changed since the last call.
    async fn start_new_day_if_due(&mut self, now: NaiveDateTime) {
        let today = start_of_day(now);
        if self.monitoring_start_time == today {
            return;
        }
        self.total_consumption =
            total_for_today(self.total_consumption, self.monitoring_start_time, now);
        self.monitoring_start_time = today;
        self.send_monitoring_update(DrinkMonitoringUpdate::TotalConsumed(self.total_consumption))
            .await;
    }

    async fn update_day_average_consumption_rate(&mut self, now: NaiveTime) -> f32 {
        let consumption_rate = day_average_rate(self.total_consumption, now);
        self.send_monitoring_update(DrinkMonitoringUpdate::DayAverageHourlyConsumptionRate(
            consumption_rate,
        ))
        .await;
        debug!(
            "Consumption rate = {} ml/hr",
            F32Ext::round(consumption_rate)
        );
        consumption_rate
    }

    async fn update_hourly_consumption_rate(&mut self) {
        trace!("Updating hourly consumption rate");

        let now = self.rtc_accessor.get_date_time();
        let time_stamp_one_hour_ago = last_hour_start(now);

        debug!(
            "Retrieving logs for hourly consumption rate calculation since {}",
            Debug2Format(&time_stamp_one_hour_ago)
        );
        let mut last_hour_consumption = 0.0;
        let mut total_entries = 0;
        trace!("Requesting log entries for hourly consumption rate calculation");
        self.monitoring_log
            .get_log_data_after_timestamp(time_stamp_one_hour_ago, &LOG_READ_CHANNEL)
            .await;

        let mut log_subscriber = LOG_READ_CHANNEL.subscriber().unwrap();
        'process_log_data: loop {
            trace!("Waiting for log data");
            let retrieved_log_message = log_subscriber.next_message_pure().await;
            trace!("Got log message");
            match retrieved_log_message {
                HistoricalLogMessage::Error() => {
                    error!("Log retrieval error when updating consumption rate. Skipping update");
                    break 'process_log_data;
                }
                HistoricalLogMessage::EndOfRead() => {
                    self.last_hour_consumption = last_hour_consumption;
                    self.send_monitoring_update(DrinkMonitoringUpdate::LastHourConsumptionRate(
                        self.last_hour_consumption,
                    ))
                    .await;
                    debug!(
                        "Calculation complete over {} log entries - last hour consumption rate = {} ml/hr",
                        total_entries,
                        F32Ext::round(last_hour_consumption)
                    );
                    break 'process_log_data;
                }
                HistoricalLogMessage::Record(entry) if is_from_wrong_date(entry.timestamp, now) => {
                }
                HistoricalLogMessage::Record(entry) => {
                    let Some(log_entry) = drink_record(&entry) else {
                        continue;
                    };
                    total_entries += 1;
                    last_hour_consumption += log_entry.get_last_consumption();
                    trace!(
                        "{} - consumption was {}",
                        Debug2Format(&entry.timestamp),
                        log_entry.get_last_consumption()
                    );
                }
            }
        }
    }

    async fn update_targets(&mut self, now: NaiveTime) {
        match self.target_mode {
            MonitoringTargetPeriodOptions::Daily => {
                let hours_left = hours_left(now, self.daily_consumption_target_time);
                self.send_monitoring_update(DrinkMonitoringUpdate::LastHour(hours_left == 1.0))
                    .await;

                self.hourly_consumption_target = required_rate(
                    self.daily_consumption_target,
                    self.total_consumption,
                    hours_left,
                );
                debug!(
                    "Hourly target (calculated from daily) is now {} (daily_target = {}, consumed = {}, hours left = {})",
                    self.hourly_consumption_target,
                    self.total_consumption,
                    self.daily_consumption_target,
                    hours_left
                );
                self.send_monitoring_update(DrinkMonitoringUpdate::TargetConsumption(
                    self.daily_consumption_target as f32,
                ))
                .await;
            }
            MonitoringTargetPeriodOptions::Hourly => {
                // no calculation required.
                debug!("Hourly target is {}", self.hourly_consumption_target);
            }
        }

        self.send_monitoring_update(DrinkMonitoringUpdate::TargetRate(
            self.hourly_consumption_target,
        ))
        .await;
    }

    /// Adds a drink, or 0, to the day's total, and works out everything that depends on it.
    async fn update(&mut self, new_consumption: f32) {
        // One time for all of it, so that midnight cannot fall in between
        let now = self.rtc_accessor.get_date_time();
        self.start_new_day_if_due(now).await;
        self.total_consumption += new_consumption;
        self.update_targets(now.time()).await;
        self.update_day_average_consumption_rate(now.time()).await;

        let snapshot = DrinkMonitorLogData::new(
            self.hourly_consumption_target,
            self.daily_consumption_target,
            self.target_mode,
            self.total_consumption,
            self.daily_consumption_target_time,
            new_consumption,
        );
        self.monitoring_log.log_data(now, snapshot).await;
    }

    /// Sets internal monitoring mode state and retrieves associated target values.
    async fn change_monitoring_mode(
        &mut self,
        mode: MonitoringTargetPeriodOptions,
        settings: &impl SettingsAccessor,
    ) {
        self.target_mode = mode;
        self.drink_monitor_publisher
            .publish(DrinkMonitoringUpdate::TargetMode(mode))
            .await;
        self.drink_monitor_publisher
            .publish(DrinkMonitoringUpdate::LastHour(false))
            .await;

        match self.target_mode {
            MonitoringTargetPeriodOptions::Hourly => {
                let hourly_setting = settings
                    .get_setting(SettingsAccessorId::MonitoringTargetHourly)
                    .await;
                if let Some(SettingValue::UInt(hourly_target)) = hourly_setting {
                    self.hourly_consumption_target = hourly_target as f32;
                } else {
                    warn!(
                        "Unable to get expected data for hourly target: {}",
                        Debug2Format(&hourly_setting)
                    );
                }
            }
            MonitoringTargetPeriodOptions::Daily => {
                let daily_setting = settings
                    .get_setting(SettingsAccessorId::MonitoringTargetDaily)
                    .await;
                if let Some(SettingValue::UInt(daily_target)) = daily_setting {
                    self.daily_consumption_target = daily_target;
                } else {
                    warn!(
                        "Unable to get expected data for daily target: {}",
                        Debug2Format(&daily_setting)
                    );
                }

                let target_time_setting = settings
                    .get_setting(SettingsAccessorId::MonitoringDailyTargetTime)
                    .await;
                if let Some(SettingValue::Time(target_time)) = target_time_setting {
                    self.daily_consumption_target_time = target_time;
                } else {
                    warn!(
                        "Unable to get expected data for daily target time: {}",
                        Debug2Format(&target_time_setting)
                    );
                }
            }
        }
        self.update(0.0).await;
    }

    /// Reads the target mode and the values that belong to it.
    async fn use_stored_mode(&mut self, settings: &impl SettingsAccessor) {
        let mode_from_settings = settings
            .get_setting(SettingsAccessorId::MonitoringTargetType)
            .await;
        let mode = MonitoringTargetPeriodOptions::from_setting(mode_from_settings);
        info!("Monitoring mode initialised to: {}", Debug2Format(&mode));
        self.change_monitoring_mode(mode, settings).await;
    }

    async fn clear_history(&mut self) {
        self.monitoring_log.clear_log().await;
        self.last_hour_consumption = 0.0;
        self.total_consumption = 0.0;
    }

    /// Restores the day's total from the log.
    ///
    /// The storage task answers only when the records of older firmware have been moved, which can take 15 seconds. More
    /// settings can change in that time than their channel holds, so this keeps reading them. It gives whether any did.
    async fn initialise_total_consumption(
        &mut self,
        settings_monitor: &mut FlashSettingsMonitor,
    ) -> bool {
        let mut settings_changed = false;
        let now = self.rtc_accessor.get_date_time();
        let day_start = start_of_day(now);

        debug!("Retrieving logs for today's consumption");
        let mut total_consumption = 0.0;
        let mut total_entries = 0;
        trace!("Requesting log entries for hourly consumption rate calculation");
        self.monitoring_log
            .get_log_data_after_timestamp(day_start, &LOG_READ_CHANNEL)
            .await;

        let mut log_subscriber = LOG_READ_CHANNEL.subscriber().unwrap();
        'process_log_data: loop {
            let log_or_settings_message = select(
                log_subscriber.next_message_pure(),
                settings_monitor.next_change(),
            )
            .await;
            let retrieved_log_message = match log_or_settings_message {
                Either::First(message) => message,
                Either::Second(_) => {
                    settings_changed = true;
                    continue;
                }
            };
            match retrieved_log_message {
                HistoricalLogMessage::Error() => {
                    self.total_consumption = total_consumption;
                    error!(
                        "Log retrieval error when calculating historical consumption. Assuming {} ml",
                        F32Ext::round(total_consumption)
                    );
                    break 'process_log_data;
                }
                HistoricalLogMessage::EndOfRead() => {
                    self.total_consumption = total_consumption;
                    info!(
                        "Looking at {} log entries - consumption since day start = {} ml",
                        total_entries,
                        F32Ext::round(self.total_consumption)
                    );
                    break 'process_log_data;
                }
                HistoricalLogMessage::Record(entry) if is_from_wrong_date(entry.timestamp, now) => {
                }
                HistoricalLogMessage::Record(entry) => {
                    let Some(log_entry) = drink_record(&entry) else {
                        continue;
                    };
                    total_entries += 1;
                    total_consumption = total_with_record(
                        total_consumption,
                        log_entry.get_last_consumption(),
                        log_entry.total(),
                    );
                    trace!(
                        "{} - consumption was {}",
                        Debug2Format(&entry.timestamp),
                        log_entry.get_last_consumption()
                    );
                }
            }
        }
        settings_changed
    }

    /// Runs the drink monitor, and next to it what reads its messages.
    pub async fn run(
        &mut self,
        application_channel_subscriber: ApplicationChannelSubscriber<'_>,
        settings: impl SettingsAccessor,
    ) {
        let requests = Requests::new();
        select(
            requests.receive(application_channel_subscriber),
            self.monitor(&requests, settings),
        )
        .await;
    }

    /// Monitor the weight scale for large deltas. Compare the positives and negatives to estimate
    /// how much fluid has been added and consumed. Report the consumption rate.
    async fn monitor(&mut self, requests: &Requests, settings: impl SettingsAccessor) {
        const MINIMUM_DELTA_FOR_STATE_CHANGE: f32 = 10.0;
        // None until the scale has worked once
        let mut last_stable_weight = self.get_stabilised_weight().await.ok();
        let mut vessel_placed_weight = last_stable_weight.unwrap_or_default();
        let mut last_reading = last_stable_weight;
        // What the scale shows with nothing on it. Tare makes that 0, but it can drift
        let mut empty_weight = 0.0;
        // Before the settings are read, so that no change is missed in between
        let mut settings_monitor = FlashSettingsMonitor::new();
        let mut empty_limit = stored_empty_limit(&settings).await;
        let mut consumption_update_ticker = Ticker::every(Duration::from_secs(60));

        self.use_stored_mode(&settings).await;

        let settings_changed = self
            .initialise_total_consumption(&mut settings_monitor)
            .await;
        if requests.clear_history.try_take().is_some() {
            self.clear_history().await;
        }
        if settings_changed {
            empty_limit = stored_empty_limit(&settings).await;
            self.use_stored_mode(&settings).await;
        }
        self.send_monitoring_update(DrinkMonitoringUpdate::TotalConsumed(self.total_consumption))
            .await;
        self.update_hourly_consumption_rate().await;
        requests.send_figures.reset();
        self.update(0.0).await;

        loop {
            let weight_update_or_consumption_tick_or_request = select4(
                self.wait_for_weight_activity(&mut last_reading),
                consumption_update_ticker.next(),
                select(requests.clear_history.wait(), requests.send_figures.wait()),
                settings_monitor.next_change(),
            )
            .await;
            match weight_update_or_consumption_tick_or_request {
                Either4::First(_) => {
                    let Ok(new_stable_weight) = self.get_stabilised_weight().await else {
                        // Weigh again once the scale works
                        last_reading = None;
                        continue;
                    };
                    let failed_since_stable = core::mem::take(&mut self.failed_since_stable);
                    let Some(previous_stable_weight) = last_stable_weight else {
                        // The scale had failed since the start, so there is nothing to compare with yet
                        vessel_placed_weight = new_stable_weight;
                        last_stable_weight = Some(new_stable_weight);
                        last_reading = last_stable_weight;
                        continue;
                    };
                    let stable_delta = new_stable_weight - previous_stable_weight;

                    // Lifted and put back lighter while the scale failed. At any other time a loss is a vessel being lifted
                    let is_back_after_drink = failed_since_stable
                        && stable_delta < -MINIMUM_DELTA_FOR_STATE_CHANGE
                        && new_stable_weight - empty_weight > MINIMUM_DELTA_FOR_STATE_CHANGE;

                    if stable_delta > MINIMUM_DELTA_FOR_STATE_CHANGE || is_back_after_drink {
                        self.update_monitoring_substate(MonitoringStateSubstates::VesselPlaced)
                            .await;
                        if !failed_since_stable {
                            self.set_scale_warning(false).await;
                        }
                        let consumption = drink_volume(vessel_placed_weight, new_stable_weight);

                        // this is not strictly accurate, but only for up to a minute and makes things more responsive,
                        // with less penalty caused by reading the flash for the history
                        self.last_hour_consumption += consumption;
                        self.send_monitoring_update(
                            DrinkMonitoringUpdate::LastHourConsumptionRate(
                                self.last_hour_consumption,
                            ),
                        )
                        .await;

                        self.update(consumption).await;

                        self.send_monitoring_update(DrinkMonitoringUpdate::Consumption(f32::max(
                            0.0,
                            consumption,
                        )))
                        .await;
                        self.send_monitoring_update(DrinkMonitoringUpdate::TotalConsumed(
                            self.total_consumption,
                        ))
                        .await;

                        vessel_placed_weight = new_stable_weight;
                        trace!("New placed weight {}", vessel_placed_weight);
                        debug!("Consumption = {} ml", consumption);
                        debug!("Total consumption = {} ml", self.total_consumption);
                    } else if stable_delta < -MINIMUM_DELTA_FOR_STATE_CHANGE {
                        self.update_monitoring_substate(MonitoringStateSubstates::VesselRemoved)
                            .await;
                        // More than this is a vessel that something was taken out of, such as a spoon
                        if new_stable_weight.abs() <= empty_limit as f32 {
                            empty_weight = new_stable_weight;
                        }
                        trace!("New removed weight {}", new_stable_weight);
                    }
                    last_stable_weight = Some(new_stable_weight);
                    last_reading = last_stable_weight;
                }
                Either4::Second(_) => {
                    // Periodic update
                    self.update_hourly_consumption_rate().await;
                    self.update(0.0).await;
                }
                Either4::Third(Either::First(())) => {
                    self.clear_history().await;
                    self.send_monitoring_update(DrinkMonitoringUpdate::LastHourConsumptionRate(
                        self.last_hour_consumption,
                    ))
                    .await;
                    self.send_monitoring_update(DrinkMonitoringUpdate::TotalConsumed(
                        self.total_consumption,
                    ))
                    .await;
                    self.update(0.0).await;
                }
                Either4::Third(Either::Second(())) => self.update(0.0).await,
                Either4::Fourth(None) => {
                    debug!("Too many changed settings. Reading them again");
                    empty_limit = stored_empty_limit(&settings).await;
                    self.use_stored_mode(&settings).await;
                }
                Either4::Fourth(Some(changed_setting)) => {
                    trace!(
                        "Handling changed setting: {:?}",
                        Debug2Format(&changed_setting)
                    );
                    let mut do_update = false;
                    match changed_setting.setting_id {
                        SettingsAccessorId::MonitoringTargetHourly => {
                            if let SettingValue::UInt(new_hourly_target) = changed_setting.value {
                                self.hourly_consumption_target = new_hourly_target as f32;
                                debug!("Hourly target is now {}", new_hourly_target);
                                do_update = true;
                            } else {
                                warn!(
                                    "Expected setting value for MonitoringTargetHourly: {}",
                                    Debug2Format(&changed_setting.value)
                                );
                            }
                        }
                        SettingsAccessorId::EmptyCoasterLimitGrams => {
                            if let SettingValue::UInt(grams) = changed_setting.value {
                                empty_limit = grams;
                            }
                        }
                        SettingsAccessorId::MonitoringTargetDaily => {
                            if let SettingValue::UInt(new_daily_target) = changed_setting.value {
                                self.daily_consumption_target = new_daily_target;
                                do_update = true;
                            } else {
                                warn!(
                                    "Expected setting value for MonitoringTargetDaily: {}",
                                    Debug2Format(&changed_setting.value)
                                );
                            }
                        }
                        SettingsAccessorId::MonitoringDailyTargetTime => {
                            if let SettingValue::Time(target_time) = changed_setting.value {
                                self.daily_consumption_target_time = target_time;
                                debug!("Target time is now {}", Debug2Format(&target_time));
                                do_update = true;
                            } else {
                                warn!(
                                    "Unable to get expected data for daily target time: {}",
                                    Debug2Format(&changed_setting.value)
                                );
                            }
                        }
                        SettingsAccessorId::MonitoringTargetType => {
                            let new_mode = MonitoringTargetPeriodOptions::from_setting(Some(
                                changed_setting.value,
                            ));
                            debug!("Monitoring mode changed to: {}", Debug2Format(&new_mode));
                            self.change_monitoring_mode(new_mode, &settings).await;
                        }
                        _ => {}
                    }
                    if do_update {
                        debug!("Updating after settings change");
                        self.update(0.0).await;
                    }
                }
            }
        }
    }
}
