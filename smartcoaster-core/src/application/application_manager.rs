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

use crate::application::application_state::{
    ApplicationState, CalibrationStateSubstates, ConfirmationId,
};
use crate::application::messaging::ApplicationData::MonitoringUpdate;
use crate::application::messaging::{
    ApplicationChannelPublisher, ApplicationData, ApplicationMessage,
};
use crate::drink_monitor::messaging::DrinkMonitorChannelSubscriber;
use crate::hmi::messaging::HmiMessage::PushButtonPressed;
use crate::hmi::messaging::{
    HmiChannelSubscriber, HmiMessage, UiActionChannelSubscriber, UiRequestMessage,
};
use crate::logging::{Debug2Format, debug, trace, warn};
use crate::storage::error_log::{ERROR_LOG, ErrorKind};
use crate::storage::settings::SettingsAccessorId;
use crate::storage::storage_task::UPDATE_MODE_REQUEST;
use crate::weight::WeighingSystem;
use embassy_futures::select::{Either, select};
use embassy_time::{Duration, Instant, Timer};
use embedded_alloc::LlffHeap as Heap;

pub struct ApplicationManager<WS> {
    app_publisher: ApplicationChannelPublisher<'static>,
    weighing_system: WS,
    heap: &'static Heap,
}

impl<WS> ApplicationManager<WS>
where
    WS: WeighingSystem,
{
    pub fn new(
        app_publisher: ApplicationChannelPublisher<'static>,
        weighing_system: WS,
        heap: &'static Heap,
    ) -> Self {
        Self {
            app_publisher,
            weighing_system,
            heap,
        }
    }

    /// Runs the application states, and passes on what the drink monitor sends in all of them.
    pub async fn run(
        &mut self,
        ui_action_receiver: UiActionChannelSubscriber<'_>,
        hmi_subscriber: HmiChannelSubscriber<'_>,
        drink_monitor_receiver: DrinkMonitorChannelSubscriber<'_>,
    ) {
        let mut states = ApplicationStates {
            app_publisher: &self.app_publisher,
            weighing_system: &mut self.weighing_system,
            heap: self.heap,
        };
        let user = UserEvents {
            requests: ui_action_receiver,
            input: hmi_subscriber,
            app_publisher: &self.app_publisher,
            is_display_on: true,
            is_press_ignored: false,
        };
        select(
            states.run(user),
            pass_on_drink_updates(&self.app_publisher, drink_monitor_receiver),
        )
        .await;
    }
}

/// Never waits for room in the application channel. The drink monitor waits for this to read its updates, and may itself
/// be the one that has to make the room.
async fn pass_on_drink_updates(
    app_publisher: &ApplicationChannelPublisher<'static>,
    mut drink_monitor_receiver: DrinkMonitorChannelSubscriber<'_>,
) {
    loop {
        let update = drink_monitor_receiver.next_message_pure().await;
        app_publisher.publish_immediate(ApplicationMessage::ApplicationDataUpdate(
            MonitoringUpdate(update),
        ));
    }
}

/// What the user does: requests from the screens, and input for them.
struct UserEvents<'a> {
    requests: UiActionChannelSubscriber<'a>,
    input: HmiChannelSubscriber<'a>,
    app_publisher: &'a ApplicationChannelPublisher<'static>,
    is_display_on: bool,
    /// The button was pressed while the display was off, so its release does not count either
    is_press_ignored: bool,
}

impl UserEvents<'_> {
    /// Waits for a request or for input that counts. Input while the display is off only turns it on.
    async fn next(&mut self) -> Either<UiRequestMessage, HmiMessage> {
        loop {
            // Requests first, so that it is known whether the display is on
            let event = select(
                self.requests.next_message_pure(),
                self.input.next_message_pure(),
            )
            .await;
            match event {
                Either::First(UiRequestMessage::DisplayIsOn(is_on)) => self.is_display_on = is_on,
                Either::Second(input) if self.is_ignored(input) => {}
                event => return event,
            }
        }
    }

    fn is_ignored(&mut self, input: HmiMessage) -> bool {
        let wakes = !self.is_display_on;
        let is_ignored = wakes || (input == PushButtonPressed(false) && self.is_press_ignored);
        if let PushButtonPressed(is_pressed) = input {
            self.is_press_ignored = is_pressed && is_ignored;
        }
        if wakes {
            self.wake_display();
        }
        is_ignored
    }

    fn wake_display(&mut self) {
        if self.app_publisher.is_full() {
            warn!("Application channel is full - the next input has to turn the display on");
            return;
        }
        self.app_publisher
            .publish_immediate(ApplicationMessage::WakeDisplay);
        // The next input counts, even if it comes before the display says that it is on
        self.is_display_on = true;
    }

    fn discard_input(&mut self) {
        while self.input.try_next_message_pure().is_some() {}
    }
}

/// The application states. Each is a function that runs until it gives the next state.
struct ApplicationStates<'a, WS> {
    app_publisher: &'a ApplicationChannelPublisher<'static>,
    weighing_system: &'a mut WS,
    heap: &'static Heap,
}

impl<WS> ApplicationStates<'_, WS>
where
    WS: WeighingSystem,
{
    const LONG_LONG_PRESS_TIME: Duration = Duration::from_secs(2);

    async fn publish_application_hmi_message(&mut self, hmi_message: HmiMessage) {
        trace!(
            "Publishing application HMI message: {:?}",
            Debug2Format(&hmi_message)
        );

        if self.app_publisher.is_full() {
            warn!("Application channel is full during HMI message send - skipping input");
            return;
        }

        self.app_publisher
            .publish_immediate(ApplicationMessage::HmiInput(hmi_message));
    }

    /// Input only turns the display on again here.
    async fn manage_error(&mut self, user: &mut UserEvents<'_>, message: &'static str) -> ! {
        self.app_publisher
            .publish(ApplicationMessage::ApplicationStateUpdate(
                ApplicationState::ErrorScreenWithMessage(message),
            ))
            .await;
        loop {
            user.next().await;
        }
    }

    async fn update_application_state(&mut self, state: ApplicationState) {
        // deliberately wait on this so it's synchronous
        self.app_publisher
            .publish(ApplicationMessage::ApplicationStateUpdate(state))
            .await;
    }

    async fn update_calibration_substate(&mut self, state: CalibrationStateSubstates) {
        self.app_publisher
            .publish(ApplicationMessage::ApplicationDataUpdate(
                ApplicationData::CalibrationSubstate(state),
            ))
            .await;
    }

    /// Ignores input from before the call, such as a press while "Please wait" was shown.
    async fn wait_for_new_press(&mut self, user: &mut UserEvents<'_>) {
        user.discard_input();
        while !matches!(user.next().await, Either::Second(PushButtonPressed(true))) {}
    }

    async fn send_application_data_update(&mut self, d: ApplicationData) {
        self.app_publisher
            .publish_immediate(ApplicationMessage::ApplicationDataUpdate(d));
    }

    async fn run(&mut self, mut user: UserEvents<'_>) {
        self.update_application_state(ApplicationState::Startup)
            .await;

        user.discard_input();

        let mut next_state = ApplicationState::Monitoring;
        loop {
            match next_state {
                ApplicationState::Startup | ApplicationState::ErrorScreenWithMessage(_) => {}
                ApplicationState::Monitoring => {
                    next_state = self.coaster_activity_monitoring(&mut user).await;
                }
                ApplicationState::TestScreen => {
                    next_state = self
                        .test_screen(ApplicationState::Settings, &mut user)
                        .await;
                }
                ApplicationState::Settings => {
                    next_state = self.settings_screen(&mut user).await;
                }
                ApplicationState::NumberEntry(setting_id) => {
                    next_state = self.number_entry_screen(&mut user, setting_id).await;
                }
                ApplicationState::TimeEntry(setting_id) => {
                    next_state = self.time_entry_screen(&mut user, setting_id).await;
                }
                ApplicationState::DateTimeEntry(_) => {
                    next_state = self.set_date_time_screen(&mut user, next_state).await;
                }
                ApplicationState::ConfirmationScreen(confirmation_id) => {
                    next_state = self.confirmation_screen(&mut user, confirmation_id).await
                }
                ApplicationState::HeapStatus => {
                    next_state = self.heap_status_screen(&mut user).await
                }
                ApplicationState::Calibration => {
                    match self.weighing_calibration_sequence(&mut user).await {
                        Ok(_) => {
                            user.discard_input();
                        }
                        Err(_) => {
                            ERROR_LOG.happen(ErrorKind::CalibrationFailed);
                            self.manage_error(&mut user, "Scale calibration failed")
                                .await;
                        }
                    }
                    next_state = ApplicationState::Settings;
                }
                ApplicationState::SetSystemDateTime => {
                    next_state = self.set_date_time_screen(&mut user, next_state).await;
                }
                ApplicationState::ErrorLog => {
                    next_state = self.error_log_screen(&mut user).await;
                }
                ApplicationState::AboutScreen => {
                    next_state = self.about_screen(&mut user).await;
                }
            }
            debug!("Changing to next_state: {:?}", next_state);
        }
    }

    /// Run the weight scale calibration sequence
    async fn weighing_calibration_sequence(
        &mut self,
        user: &mut UserEvents<'_>,
    ) -> Result<(), WS::Error> {
        self.update_application_state(ApplicationState::Calibration)
            .await;
        self.update_calibration_substate(CalibrationStateSubstates::Tare)
            .await;
        self.wait_for_new_press(user).await;
        self.update_calibration_substate(CalibrationStateSubstates::Wait)
            .await;
        self.weighing_system.stabilize_measurements().await?;
        self.weighing_system.tare().await?;
        let calibration_mass = 500;
        self.update_calibration_substate(CalibrationStateSubstates::Calibration(calibration_mass))
            .await;
        self.wait_for_new_press(user).await;
        self.update_calibration_substate(CalibrationStateSubstates::Wait)
            .await;
        self.weighing_system
            .calibrate(calibration_mass as f32)
            .await?;
        self.update_calibration_substate(CalibrationStateSubstates::CalibrationDone)
            .await;
        Timer::after(Duration::from_secs(2)).await;
        Ok(())
    }

    async fn coaster_activity_monitoring(&mut self, user: &mut UserEvents<'_>) -> ApplicationState {
        self.update_application_state(ApplicationState::Monitoring)
            .await;

        loop {
            let ui_or_hmi = user.next().await;

            match ui_or_hmi {
                Either::First(ui_action_message) => {
                    if let UiRequestMessage::ChangeState(new_state) = ui_action_message {
                        return new_state;
                    }
                }
                Either::Second(hmi_message) => {
                    self.publish_application_hmi_message(hmi_message).await;
                }
            }
        }
    }

    /// Manage the data and behaviour for the system test screen that shows button, encoder and
    /// weight. Long press will exit the state.
    async fn test_screen(
        &mut self,
        exit_to: ApplicationState,
        user: &mut UserEvents<'_>,
    ) -> ApplicationState {
        self.update_application_state(ApplicationState::TestScreen)
            .await;
        self.weighing_system.discard_old_readings();
        let mut press_start = Instant::now();
        loop {
            let user_or_weight_message =
                select(user.next(), self.weighing_system.get_reading()).await;

            match user_or_weight_message {
                Either::First(Either::First(_)) => {}
                Either::First(Either::Second(hmi_message)) => {
                    self.publish_application_hmi_message(hmi_message).await;
                    match hmi_message {
                        PushButtonPressed(true) => {
                            press_start = Instant::now();
                        }
                        PushButtonPressed(false) => {
                            if press_start.elapsed() >= Self::LONG_LONG_PRESS_TIME {
                                debug!("LONG_LONG_PRESS_TIME exceeded");
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                Either::Second(weight_reading) => {
                    match weight_reading {
                        Ok(w) => {
                            self.app_publisher.publish_immediate(
                                ApplicationMessage::ApplicationDataUpdate(ApplicationData::Weight(
                                    w,
                                )),
                            );
                        } // just send on weight for now so it updates on screen
                        Err(_) => self.manage_error(user, "Scale reading failed").await,
                    }
                }
            }
        }
        exit_to
    }

    async fn settings_screen(&mut self, user: &mut UserEvents<'_>) -> ApplicationState {
        self.update_application_state(ApplicationState::Settings)
            .await;

        loop {
            let ui_or_hmi = user.next().await;

            match ui_or_hmi {
                Either::First(ui_action_message) => {
                    trace!("UI Request Message: {:?}", Debug2Format(&ui_action_message));
                    match ui_action_message {
                        UiRequestMessage::ChangeState(new_state) => {
                            return new_state;
                        }
                        UiRequestMessage::ChangeLedBrightness(new_brightness) => {
                            self.app_publisher.publish_immediate(
                                ApplicationMessage::ApplicationDataUpdate(
                                    ApplicationData::LedBrightness(new_brightness),
                                ),
                            );
                        }
                        UiRequestMessage::ChangeDisplayBrightness(new_brightness) => {
                            self.app_publisher.publish_immediate(
                                ApplicationMessage::ApplicationDataUpdate(
                                    ApplicationData::DisplayBrightness(new_brightness),
                                ),
                            );
                        }
                        UiRequestMessage::ChangeDisplayTimeout(new_timeout) => {
                            self.app_publisher.publish_immediate(
                                ApplicationMessage::ApplicationDataUpdate(
                                    ApplicationData::DisplayTimeout(new_timeout),
                                ),
                            );
                        }
                        UiRequestMessage::ClearHistoricalConsumptionLog()
                        | UiRequestMessage::ClearErrorLog
                        | UiRequestMessage::StartUpdateMode
                        | UiRequestMessage::DisplayIsOn(_) => {}
                    }
                }
                Either::Second(hmi_message) => {
                    self.publish_application_hmi_message(hmi_message).await;
                }
            }
        }
    }

    async fn set_date_time_screen(
        &mut self,
        user: &mut UserEvents<'_>,
        enter_state: ApplicationState,
    ) -> ApplicationState {
        self.update_application_state(enter_state).await;
        loop {
            let ui_or_hmi = user.next().await;

            match ui_or_hmi {
                Either::First(ui_action_message) => {
                    if let UiRequestMessage::ChangeState(new_state) = ui_action_message {
                        return new_state;
                    }
                }
                Either::Second(hmi_message) => {
                    self.publish_application_hmi_message(hmi_message).await;
                }
            }
        }
    }

    async fn about_screen(&mut self, user: &mut UserEvents<'_>) -> ApplicationState {
        self.update_application_state(ApplicationState::AboutScreen)
            .await;
        loop {
            let ui_or_hmi = user.next().await;

            match ui_or_hmi {
                Either::First(ui_action_message) => {
                    if let UiRequestMessage::ChangeState(new_state) = ui_action_message {
                        return new_state;
                    }
                }
                Either::Second(hmi_message) => {
                    self.publish_application_hmi_message(hmi_message).await;
                }
            }
        }
    }

    async fn heap_status_screen(&mut self, user: &mut UserEvents<'_>) -> ApplicationState {
        self.update_application_state(ApplicationState::HeapStatus)
            .await;

        self.send_application_data_update(ApplicationData::HeapStatus {
            used: self.heap.used(),
            free: self.heap.free(),
        })
        .await;

        loop {
            let ui_or_hmi = user.next().await;

            match ui_or_hmi {
                Either::First(ui_action_message) => match ui_action_message {
                    UiRequestMessage::ChangeState(new_state) => {
                        return new_state;
                    }
                    _ => {}
                },
                Either::Second(hmi_message) => {
                    self.publish_application_hmi_message(hmi_message).await;
                }
            }
        }
    }

    async fn error_log_screen(&mut self, user: &mut UserEvents<'_>) -> ApplicationState {
        self.update_application_state(ApplicationState::ErrorLog)
            .await;
        loop {
            let ui_or_hmi = user.next().await;

            match ui_or_hmi {
                Either::First(ui_action_message) => {
                    if let UiRequestMessage::ChangeState(new_state) = ui_action_message {
                        return new_state;
                    }
                }
                Either::Second(hmi_message) => {
                    self.publish_application_hmi_message(hmi_message).await;
                }
            }
        }
    }

    async fn time_entry_screen(
        &mut self,
        user: &mut UserEvents<'_>,
        setting_id: SettingsAccessorId,
    ) -> ApplicationState {
        self.update_application_state(ApplicationState::TimeEntry(setting_id))
            .await;
        loop {
            let ui_or_hmi = user.next().await;

            match ui_or_hmi {
                Either::First(ui_action_message) => {
                    if let UiRequestMessage::ChangeState(new_state) = ui_action_message {
                        return new_state;
                    }
                }
                Either::Second(hmi_message) => {
                    self.publish_application_hmi_message(hmi_message).await;
                }
            }
        }
    }

    async fn number_entry_screen(
        &mut self,
        user: &mut UserEvents<'_>,
        setting_id: SettingsAccessorId,
    ) -> ApplicationState {
        self.update_application_state(ApplicationState::NumberEntry(setting_id))
            .await;
        loop {
            let ui_or_hmi = user.next().await;

            match ui_or_hmi {
                Either::First(ui_action_message) => {
                    if let UiRequestMessage::ChangeState(new_state) = ui_action_message {
                        return new_state;
                    }
                }
                Either::Second(hmi_message) => {
                    self.publish_application_hmi_message(hmi_message).await;
                }
            }
        }
    }

    async fn confirmation_screen(
        &mut self,
        user: &mut UserEvents<'_>,
        confirmation_id: ConfirmationId,
    ) -> ApplicationState {
        self.update_application_state(ApplicationState::ConfirmationScreen(confirmation_id))
            .await;
        loop {
            let ui_or_hmi = user.next().await;

            match ui_or_hmi {
                Either::First(ui_action_message) => {
                    if let UiRequestMessage::ClearHistoricalConsumptionLog() = ui_action_message {
                        self.app_publisher
                            .publish_immediate(ApplicationMessage::ClearHistoricalConsumptionLog);
                    }
                    if ui_action_message == UiRequestMessage::ClearErrorLog {
                        ERROR_LOG.clear();
                    }
                    if ui_action_message == UiRequestMessage::StartUpdateMode
                        && confirmation_id == ConfirmationId::StartUpdateMode
                    {
                        UPDATE_MODE_REQUEST.signal(());
                    }
                    if let UiRequestMessage::ChangeState(new_state) = ui_action_message {
                        return new_state;
                    }
                }
                Either::Second(hmi_message) => {
                    self.publish_application_hmi_message(hmi_message).await;
                }
            }
        }
    }
}
