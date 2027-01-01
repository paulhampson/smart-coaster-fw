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

use crate::application::application_state::{ApplicationState, ConfirmationId};
use crate::application::messaging::{
    ApplicationChannelSubscriber, ApplicationData, ApplicationMessage,
};
use crate::drink_monitor::messaging::DrinkMonitoringUpdate;
use crate::hmi::messaging::{HmiMessage, UiActionChannelPublisher, UiRequestMessage};
use crate::hmi::rotary_encoder::Direction;
use crate::hmi::screens::monitoring::MonitoringScreen;
use crate::hmi::screens::settings_menu::SettingMenu;
use crate::hmi::screens::settings_menu::display_options::DisplayTimeoutOptions;
use crate::hmi::screens::settings_menu::monitoring_options::MonitoringTargetPeriodOptions;
use crate::hmi::screens::settings_screens::about::{AboutScreen, BuildInfo};
use crate::hmi::screens::settings_screens::calibration::CalibrationScreens;
use crate::hmi::screens::settings_screens::confirmation::ConfirmationScreen;
use crate::hmi::screens::settings_screens::error_log::ErrorLogScreen;
use crate::hmi::screens::settings_screens::heap_status::HeapStatusScreen;
use crate::hmi::screens::settings_screens::set_date_time::SetDateTimeScreen;
use crate::hmi::screens::settings_screens::set_number::SetNumberScreen;
use crate::hmi::screens::settings_screens::set_time::SetTimeScreen;
use crate::hmi::screens::settings_screens::test_mode::TestModeScreen;
use crate::hmi::screens::{UiDrawer, UiInput, UiInputHandler};
use crate::logging::{Debug2Format, debug, error, trace, warn};
use crate::rtc::accessor::RtcAccessor;
use crate::storage::error_log::{ERROR_LOG, ErrorKind};
use crate::storage::settings::{
    DEFAULT_DAILY_TARGET_TIME, DEFAULT_EMPTY_COASTER_LIMIT, SettingValue, SettingsAccessor,
    SettingsAccessorId,
};
use chrono::{NaiveDateTime, NaiveTime};
use embassy_futures::select::{Either4, select4};
use embassy_sync::pubsub::WaitResult;
use embassy_time::{Duration, Instant, Ticker, Timer};
use sh1106::mode::GraphicsMode;
use smartcoaster_shared_utils::screen_text::draw_message_screen;

const DEFAULT_BRIGHTNESS: u8 = 128;

fn timeout_from_minutes(minutes: u8) -> Duration {
    let minutes = DisplayTimeoutOptions::minutes_to_use(minutes);
    Duration::from_secs(u64::from(minutes) * 60)
}

pub struct DisplayManager<'a, DI, SA>
where
    DI: sh1106::interface::DisplayInterface,
    SA: SettingsAccessor,
{
    app_channel_subscriber: ApplicationChannelSubscriber<'static>,
    ui_action_publisher: UiActionChannelPublisher<'static>,
    display: GraphicsMode<DI>,

    display_state: ApplicationState,
    last_display_update: Instant,
    /// When to do a redraw that came too soon after the last one
    delayed_redraw: Option<Instant>,
    display_timeout: Duration,

    settings_screen: SettingMenu<'a, SA>,
    test_mode_screen: TestModeScreen,
    monitoring_screen: MonitoringScreen<'a, SA>,
    heap_status_screen: HeapStatusScreen,
    error_log_screen: ErrorLogScreen,
    calibration_screens: CalibrationScreens,
    set_date_time_screen: SetDateTimeScreen<'a, SA>,
    number_setting_screen: SetNumberScreen<'a, SA>,
    time_entry_screen: SetTimeScreen<'a, SA>,
    confirmation_screen: ConfirmationScreen,
    about_screen: AboutScreen,

    settings: &'a SA,
    rtc_accessor: RtcAccessor,
}

impl<'a, DI, SA> DisplayManager<'a, DI, SA>
where
    DI: sh1106::interface::DisplayInterface,
    SA: SettingsAccessor,
{
    /// The least time from the end of one redraw to the start of the next
    const REDRAW_PAUSE: Duration = Duration::from_millis(1000 / 30);

    pub async fn new(
        mut display: GraphicsMode<DI>,
        app_channel_subscriber: ApplicationChannelSubscriber<'static>,
        ui_action_publisher: UiActionChannelPublisher<'static>,
        settings: &'a SA,
        build_info: &'static BuildInfo,
    ) -> Self {
        let _ = display.init().map_err(|_| error!("Failed to init display"));
        display.clear();
        let flushed = display.flush();
        ERROR_LOG.report(ErrorKind::DisplayNotAnswering, &flushed);
        let _ = flushed.map_err(|_| error!("Failed to flush display"));

        let rtc_accessor =
            RtcAccessor::new().unwrap_or_else(|_| panic!("Failed to get RTC accessor"));

        let mut s = Self {
            app_channel_subscriber,
            ui_action_publisher,
            display,

            display_state: ApplicationState::Startup,
            last_display_update: Instant::MIN,
            delayed_redraw: None,
            display_timeout: timeout_from_minutes(DisplayTimeoutOptions::DEFAULT),

            settings_screen: SettingMenu::new(settings, build_info.bootloader_version.is_some())
                .await,
            test_mode_screen: TestModeScreen::new(),
            monitoring_screen: MonitoringScreen::new(settings).await,
            heap_status_screen: HeapStatusScreen::new(),
            error_log_screen: ErrorLogScreen::new(),
            calibration_screens: CalibrationScreens::new(),
            set_date_time_screen: SetDateTimeScreen::new(
                "Default",
                NaiveDateTime::default(),
                None,
                settings,
            ),
            number_setting_screen: SetNumberScreen::new(
                // set some default values, these are changed as required
                "Default",
                "X",
                0,
                0,
                1000,
                SettingsAccessorId::MonitoringTargetDaily,
                settings,
            ),
            time_entry_screen: SetTimeScreen::new(
                "Default",
                NaiveTime::from_hms_opt(0, 0, 0).unwrap(),
                SettingsAccessorId::MonitoringDailyTargetTime,
                settings,
            ),
            confirmation_screen: ConfirmationScreen::new(
                "Default",
                "Default",
                UiRequestMessage::ClearHistoricalConsumptionLog(),
            ),
            about_screen: AboutScreen::new(build_info),

            settings,
            rtc_accessor,
        };
        Self::set_display_brightness_from_settings(&mut s).await;
        s.display_timeout = Self::get_display_timeout_from_settings(&mut s).await;
        s
    }

    async fn set_display_brightness_from_settings(&mut self) {
        let display_brightness: u8 = if let Some(result) = self
            .settings
            .get_setting(SettingsAccessorId::SystemDisplayBrightness)
            .await
        {
            match result {
                SettingValue::SmallUInt(v) => v,
                _ => DEFAULT_BRIGHTNESS,
            }
        } else {
            DEFAULT_BRIGHTNESS
        };

        self.display
            .set_contrast(display_brightness)
            .unwrap_or_else(|_| warn!("Failed to set display brightness"));
    }

    async fn get_display_timeout_from_settings(&mut self) -> Duration {
        let display_timeout: u8 = if let Some(result) = self
            .settings
            .get_setting(SettingsAccessorId::DisplayTimeoutMinutes)
            .await
        {
            match result {
                SettingValue::SmallUInt(v) => v,
                _ => DisplayTimeoutOptions::DEFAULT,
            }
        } else {
            DisplayTimeoutOptions::DEFAULT
        };
        debug!("Restored display_timeout={:?}", display_timeout);
        timeout_from_minutes(display_timeout)
    }

    async fn setup_system_date_time_setting(&mut self) {
        self.set_date_time_screen = SetDateTimeScreen::new(
            "System Date & Time",
            self.rtc_accessor.get_date_time(),
            None,
            self.settings,
        )
    }

    async fn setup_monitoring_target_time_selection(&mut self) {
        let value = if let Some(SettingValue::Time(value)) = self
            .settings
            .get_setting(SettingsAccessorId::MonitoringDailyTargetTime)
            .await
        {
            value
        } else {
            DEFAULT_DAILY_TARGET_TIME
        };

        self.time_entry_screen = SetTimeScreen::new(
            "Daily Target Time",
            value,
            SettingsAccessorId::MonitoringDailyTargetTime,
            self.settings,
        )
    }

    async fn setup_consumption_log_reset_confirmation(&mut self) {
        self.confirmation_screen = ConfirmationScreen::new(
            "",
            "Are you sure you wish to clear the historical consumption data?",
            UiRequestMessage::ClearHistoricalConsumptionLog(),
        )
    }

    async fn setup_monitoring_target_value_selection(&mut self) {
        let target_type = self
            .settings
            .get_setting(SettingsAccessorId::MonitoringTargetType)
            .await;
        let monitoring_target = MonitoringTargetPeriodOptions::from_setting(target_type);

        let accessor_id = match monitoring_target {
            MonitoringTargetPeriodOptions::Daily => SettingsAccessorId::MonitoringTargetDaily,
            MonitoringTargetPeriodOptions::Hourly => SettingsAccessorId::MonitoringTargetHourly,
        };

        let properties = accessor_id.get_numeric_properties().unwrap();
        let value = if let SettingValue::UInt(value) = self
            .settings
            .get_setting(accessor_id)
            .await
            .unwrap_or(SettingValue::UInt(0))
        {
            value
        } else {
            0u32
        };

        self.number_setting_screen = SetNumberScreen::new(
            monitoring_target.title(),
            monitoring_target.units(),
            value,
            properties.minimum_value,
            properties.maximum_value,
            accessor_id,
            self.settings,
        );
    }

    async fn setup_empty_limit_selection(&mut self) {
        let accessor_id = SettingsAccessorId::EmptyCoasterLimitGrams;
        let properties = accessor_id.get_numeric_properties().unwrap();
        let value = match self.settings.get_setting(accessor_id).await {
            Some(SettingValue::UInt(grams)) => grams,
            _ => DEFAULT_EMPTY_COASTER_LIMIT,
        };

        self.number_setting_screen = SetNumberScreen::new(
            "Empty up to",
            "g",
            value,
            properties.minimum_value,
            properties.maximum_value,
            accessor_id,
            self.settings,
        );
    }

    pub async fn set_display_state(&mut self, display_state: ApplicationState) {
        debug!("Display state: {:?}", display_state);

        if let ApplicationState::NumberEntry(setting_id) = display_state
            && setting_id == SettingsAccessorId::MonitoringTargetDaily
        {
            self.setup_monitoring_target_value_selection().await
        }
        if display_state
            == ApplicationState::NumberEntry(SettingsAccessorId::EmptyCoasterLimitGrams)
        {
            self.setup_empty_limit_selection().await
        }
        if let ApplicationState::TimeEntry(setting_id) = display_state
            && setting_id == SettingsAccessorId::MonitoringDailyTargetTime
        {
            self.setup_monitoring_target_time_selection().await
        }
        if let ApplicationState::ConfirmationScreen(confirmation_id) = display_state
            && confirmation_id == ConfirmationId::ClearHistoricalConsumptionLog
        {
            self.setup_consumption_log_reset_confirmation().await;
        }

        if display_state == ApplicationState::ConfirmationScreen(ConfirmationId::ClearErrorLog) {
            self.confirmation_screen = ConfirmationScreen::new(
                "",
                "Are you sure you wish to clear the error log?",
                UiRequestMessage::ClearErrorLog,
            );
        }
        if display_state == ApplicationState::ConfirmationScreen(ConfirmationId::StartUpdateMode) {
            self.confirmation_screen = ConfirmationScreen::new(
                "",
                "Restart in update mode? To leave it, turn the power off and on.",
                UiRequestMessage::StartUpdateMode,
            );
        }
        if display_state == ApplicationState::ErrorLog {
            self.error_log_screen = ErrorLogScreen::new();
        }

        if let ApplicationState::SetSystemDateTime = display_state {
            self.setup_system_date_time_setting().await;
        }

        // The other screens that lead to the settings were opened from there, so the menu stays where it was
        if self.display_state == ApplicationState::Monitoring
            && display_state == ApplicationState::Settings
        {
            self.settings_screen.reset();
        }

        self.display_state = display_state;
        let dt = self.rtc_accessor.get_date_time();
        self.route_ui_input(UiInput::DateTimeUpdate(dt)).await;
        self.update_now(true).await;
    }

    pub async fn update_screen(&mut self) {
        if self.last_display_update.elapsed() < Self::REDRAW_PAUSE {
            self.delayed_redraw = Some(self.last_display_update + Self::REDRAW_PAUSE);
            return;
        }
        trace!("Update screen");
        self.update_now(true).await;
    }

    /// Without `scroll`, long lines stay where they are.
    async fn update_now(&mut self, scroll: bool) {
        self.delayed_redraw = None;
        self.display.clear();
        match self.display_state {
            ApplicationState::Startup => {
                draw_message_screen(&mut self.display, "Starting up...").unwrap()
            }

            ApplicationState::ErrorScreenWithMessage(s) => {
                draw_message_screen(&mut self.display, s).unwrap()
            }

            ApplicationState::TestScreen => self.test_mode_screen.draw(&mut self.display).unwrap(),
            ApplicationState::Settings => self.settings_screen.draw(&mut self.display).unwrap(),
            ApplicationState::Monitoring => self.monitoring_screen.draw(&mut self.display).unwrap(),
            ApplicationState::HeapStatus => {
                self.heap_status_screen.draw(&mut self.display).unwrap()
            }
            ApplicationState::ErrorLog => self.error_log_screen.draw(&mut self.display).unwrap(),
            ApplicationState::Calibration => {
                self.calibration_screens.draw(&mut self.display).unwrap()
            }
            ApplicationState::SetSystemDateTime | ApplicationState::DateTimeEntry(_) => {
                self.set_date_time_screen.draw(&mut self.display).unwrap()
            }
            ApplicationState::NumberEntry(_) => {
                self.number_setting_screen.draw(&mut self.display).unwrap()
            }
            ApplicationState::AboutScreen => {
                if scroll {
                    self.about_screen.update_pre_draw_actions(&self.display);
                }
                self.about_screen.draw(&mut self.display).unwrap()
            }
            ApplicationState::TimeEntry(_) => {
                self.time_entry_screen.draw(&mut self.display).unwrap()
            }
            ApplicationState::ConfirmationScreen(_) => {
                self.confirmation_screen.draw(&mut self.display).unwrap()
            }
        }

        let flushed = self.display.flush();
        ERROR_LOG.report(ErrorKind::DisplayNotAnswering, &flushed);
        flushed.unwrap_or_else(|_| error!("Display flush failed"));
        self.last_display_update = Instant::now();
    }

    async fn route_ui_input(&mut self, input: UiInput) {
        trace!("Route UI input received: {}", Debug2Format(&input));
        match self.display_state {
            ApplicationState::Startup => {}
            ApplicationState::ErrorScreenWithMessage(_) => {}

            ApplicationState::Settings => {
                self.settings_screen
                    .ui_input_handler(input, &self.ui_action_publisher)
                    .await
            }
            ApplicationState::TestScreen => {
                self.test_mode_screen
                    .ui_input_handler(input, &self.ui_action_publisher)
                    .await
            }
            ApplicationState::Monitoring => {
                self.monitoring_screen
                    .ui_input_handler(input, &self.ui_action_publisher)
                    .await
            }
            ApplicationState::HeapStatus => {
                self.heap_status_screen
                    .ui_input_handler(input, &self.ui_action_publisher)
                    .await
            }
            ApplicationState::ErrorLog => {
                self.error_log_screen
                    .ui_input_handler(input, &self.ui_action_publisher)
                    .await
            }
            ApplicationState::Calibration => {
                self.calibration_screens
                    .ui_input_handler(input, &self.ui_action_publisher)
                    .await
            }
            ApplicationState::SetSystemDateTime | ApplicationState::DateTimeEntry(_) => {
                self.set_date_time_screen
                    .ui_input_handler(input, &self.ui_action_publisher)
                    .await
            }
            ApplicationState::NumberEntry(_) => {
                self.number_setting_screen
                    .ui_input_handler(input, &self.ui_action_publisher)
                    .await
            }
            ApplicationState::TimeEntry(_) => {
                self.time_entry_screen
                    .ui_input_handler(input, &self.ui_action_publisher)
                    .await
            }
            ApplicationState::ConfirmationScreen(_) => {
                self.confirmation_screen
                    .ui_input_handler(input, &self.ui_action_publisher)
                    .await;
            }
            ApplicationState::AboutScreen => {
                self.about_screen
                    .ui_input_handler(input, &self.ui_action_publisher)
                    .await
            }
        }
    }

    pub async fn run(&mut self) {
        self.update_screen().await;
        let mut update_ticker = Ticker::every(Duration::from_millis(200));
        let mut last_activity = Instant::now();
        let mut screen_off = false;

        loop {
            trace!("Waiting for next display update message or tick");
            let wait_result = select4(
                self.app_channel_subscriber.next_message(),
                update_ticker.next(),
                self.rtc_accessor.wait_for_next_second(),
                Timer::at(self.delayed_redraw.unwrap_or(Instant::MAX)),
            )
            .await;
            let mut is_drawn = false;
            match wait_result {
                Either4::First(w) => match w {
                    WaitResult::Lagged(count) => {
                        warn! {"Display lost {} messages from application channel", count}
                    }
                    WaitResult::Message(message) => {
                        trace!("App message: {}", Debug2Format(&message));
                        match message {
                            ApplicationMessage::ClearHistoricalConsumptionLog => {}
                            ApplicationMessage::WakeDisplay => last_activity = Instant::now(),
                            ApplicationMessage::HmiInput(hmi_message) => {
                                last_activity = Instant::now();
                                match hmi_message {
                                    HmiMessage::EncoderUpdate(direction) => {
                                        trace!("Encoder update: {:?}", Debug2Format(&direction));
                                        match direction {
                                            Direction::Clockwise => {
                                                self.route_ui_input(UiInput::EncoderClockwise).await
                                            }
                                            Direction::CounterClockwise => {
                                                self.route_ui_input(
                                                    UiInput::EncoderCounterClockwise,
                                                )
                                                .await
                                            }
                                            Direction::None => {}
                                        }
                                    }
                                    HmiMessage::PushButtonPressed(is_pressed) => {
                                        trace!("Button pressed {:?} ", is_pressed);
                                        match is_pressed {
                                            true => self.route_ui_input(UiInput::ButtonPress).await,
                                            false => {
                                                self.route_ui_input(UiInput::ButtonRelease).await
                                            }
                                        }
                                    }
                                }
                            }
                            ApplicationMessage::ApplicationStateUpdate(new_state) => {
                                trace!("Set display state");
                                self.set_display_state(new_state).await;
                                is_drawn = true;
                                last_activity = Instant::now();
                            }
                            ApplicationMessage::ApplicationDataUpdate(data_update) => {
                                match data_update {
                                    ApplicationData::DisplayBrightness(new_display_brightness) => {
                                        last_activity = Instant::now();
                                        trace!("Brightness update: {:?}", new_display_brightness);
                                        self.display
                                            .set_contrast(new_display_brightness)
                                            .unwrap_or_else(|_| {
                                                warn!("Failed to set display brightness")
                                            });
                                        self.settings
                                            .save_setting(
                                                SettingsAccessorId::SystemDisplayBrightness,
                                                SettingValue::SmallUInt(new_display_brightness),
                                            )
                                            .await
                                            .unwrap_or_else(|e| {
                                                warn!(
                                                    "Failed to save display brightness: {}",
                                                    Debug2Format(&e)
                                                );
                                            });
                                    }
                                    ApplicationData::DisplayTimeout(new_display_timeout) => {
                                        trace!("New display timeout: {:?}", new_display_timeout);
                                        self.display_timeout =
                                            timeout_from_minutes(new_display_timeout);
                                        self.settings
                                            .save_setting(
                                                SettingsAccessorId::DisplayTimeoutMinutes,
                                                SettingValue::SmallUInt(new_display_timeout),
                                            )
                                            .await
                                            .unwrap_or_else(|e| {
                                                warn!(
                                                    "Failed to save display timeout: {}",
                                                    Debug2Format(&e)
                                                );
                                            });
                                    }
                                    ApplicationData::MonitoringUpdate(update) => {
                                        trace!("Monitoring update");
                                        // New figures arrive every minute, so they must not keep the display on. Nor
                                        // does anything that happens while another screen is shown.
                                        if self.display_state == ApplicationState::Monitoring
                                            && let DrinkMonitoringUpdate::UpdateMonitoringSubstate(
                                                _,
                                            ) = update
                                        {
                                            last_activity = Instant::now();
                                        }
                                        // Also while another screen is shown, so that it is up to date on the return
                                        self.monitoring_screen
                                            .ui_input_handler(
                                                UiInput::ApplicationData(data_update),
                                                &self.ui_action_publisher,
                                            )
                                            .await;
                                    }
                                    _ => {
                                        trace!("App data update");
                                        if let ApplicationData::CalibrationSubstate(_) = data_update
                                        {
                                            last_activity = Instant::now();
                                        }
                                        self.route_ui_input(UiInput::ApplicationData(data_update))
                                            .await;
                                    }
                                }
                            }
                        }
                    }
                },
                Either4::Second(_) => {
                    trace!("Display update tick");
                }
                Either4::Third(dt) => {
                    trace!("RTC update");
                    if self.display_state != ApplicationState::SetSystemDateTime {
                        trace!("DateTime update");
                        self.route_ui_input(UiInput::DateTimeUpdate(dt)).await;
                    }
                }
                Either4::Fourth(()) => {
                    trace!("Delayed redraw");
                    self.delayed_redraw = None;
                    if !screen_off {
                        // An extra redraw, so it must not make the text on the About screen move faster
                        self.update_now(false).await;
                    }
                    continue;
                }
            }
            // In any state, because the user may have left the monitoring screen before there was room
            self.monitoring_screen.save_layout().await;
            if last_activity.elapsed() > self.display_timeout {
                if !screen_off {
                    debug!(
                        "Display timeout reached - turning display off - {} sec",
                        self.display_timeout.as_secs()
                    );
                    self.ui_action_publisher
                        .publish_immediate(UiRequestMessage::DisplayIsOn(false));
                    self.display.clear();
                    self.display
                        .flush()
                        .unwrap_or_else(|_| warn!("Display flush failed"));
                    screen_off = true;
                }
            } else {
                if screen_off {
                    screen_off = false;
                    self.ui_action_publisher
                        .publish_immediate(UiRequestMessage::DisplayIsOn(true));
                }
                if !is_drawn {
                    self.update_screen().await;
                }
            }
        }
    }
}
