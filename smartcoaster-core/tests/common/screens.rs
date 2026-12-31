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

//! Runs the real display manager and reads its screens from the display recorder.

use super::{MemorySettings, run_slowly, wait_ms};
use chrono::{NaiveDate, NaiveDateTime};
use core::convert::Infallible;
use embassy_futures::select::{Either, select};
use embassy_sync::pubsub::PubSubChannel;
use sh1106::interface::DisplayInterface;
use smartcoaster_core::application::application_state::ApplicationState;
use smartcoaster_core::application::messaging::{
    ApplicationChannel, ApplicationChannelPublisher, ApplicationData, ApplicationMessage,
};
use smartcoaster_core::hmi::display::DisplayManager;
use smartcoaster_core::hmi::display_recorder::{DisplayMirror, Frame, Recorder};
use smartcoaster_core::hmi::messaging::{HmiMessage, UiActionChannel};
use smartcoaster_core::hmi::rotary_encoder::Direction;
use smartcoaster_core::hmi::screens::settings_screens::about::BuildInfo;
use smartcoaster_core::rtc::signal::RTC_TIME_UPDATE;

pub const BUILD_INFO: BuildInfo = BuildInfo {
    package_version: "2026.2.0",
    version: "1.2.3",
    bootloader_version: Some("0.5.0"),
    repository: "https://github.com/paulhampson/smart-coaster-fw",
    license: "GPL-3.0",
    git_version: Some("v2026.2.0"),
    git_commit_hash_short: Some("abc1234"),
    git_dirty: Some(false),
};

/// Longer than the time between two redraws.
const REDRAW_MS: u64 = 250;

/// 14:25:36 on 14 March 2026. Every test shares the clock, so they all use this time.
pub fn date_time() -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(2026, 3, 14).unwrap();
    date.and_hms_opt(14, 25, 36).unwrap()
}

/// Stands in for the I2C link to the display.
pub struct NoPanel;

impl DisplayInterface for NoPanel {
    type Error = Infallible;

    fn init(&mut self) -> Result<(), Infallible> {
        Ok(())
    }

    fn send_commands(&mut self, _: &[u8]) -> Result<(), Infallible> {
        Ok(())
    }

    fn send_data(&mut self, _: &[u8]) -> Result<(), Infallible> {
        Ok(())
    }
}

/// A running display manager. The test takes the place of the application manager.
pub struct Screens {
    application: ApplicationChannelPublisher<'static>,
    mirror: &'static DisplayMirror,
}

impl Screens {
    pub async fn state(&self, state: ApplicationState) {
        self.send(ApplicationMessage::ApplicationStateUpdate(state))
            .await;
    }

    pub async fn data(&self, data: ApplicationData) {
        self.send(ApplicationMessage::ApplicationDataUpdate(data))
            .await;
    }

    /// Works the controls: `+` turns the encoder clockwise, `-` turns it back, and `.` presses the button.
    pub async fn input(&self, inputs: &str) {
        for input in inputs.chars() {
            let message = match input {
                '+' => HmiMessage::EncoderUpdate(Direction::Clockwise),
                '-' => HmiMessage::EncoderUpdate(Direction::CounterClockwise),
                '.' => HmiMessage::PushButtonPressed(true),
                _ => panic!("unknown input {input}"),
            };
            self.send(ApplicationMessage::HmiInput(message)).await;
        }
    }

    /// The screen once everything sent so far has been drawn.
    pub async fn frame(&self) -> Frame {
        wait_ms(REDRAW_MS).await;
        self.mirror.read().expect("a frame is partly written")
    }

    /// The screen now. For screens that change with each redraw.
    pub fn latest_frame(&self) -> Frame {
        self.mirror.read().expect("a frame is partly written")
    }

    async fn send(&self, message: ApplicationMessage) {
        self.application.publish(message).await;
        wait_ms(2).await;
    }
}

pub fn with_screens(
    settings: &MemorySettings,
    build_info: BuildInfo,
    script: impl AsyncFnOnce(Screens),
) {
    let application: &'static ApplicationChannel = Box::leak(Box::new(PubSubChannel::new()));
    let requests: &'static UiActionChannel = Box::leak(Box::new(PubSubChannel::new()));
    let mirror: &'static DisplayMirror = Box::leak(Box::new(DisplayMirror::new()));

    run_slowly(async {
        RTC_TIME_UPDATE.sender().send(date_time());
        let mut manager = DisplayManager::new(
            Recorder::graphics_mode(NoPanel, mirror),
            application.subscriber().unwrap(),
            requests.publisher().unwrap(),
            &settings,
            Box::leak(Box::new(build_info)),
        )
        .await;
        let screens = Screens {
            application: application.publisher().unwrap(),
            mirror,
        };
        match select(manager.run(), script(screens)).await {
            Either::First(()) => panic!("the display manager stopped"),
            Either::Second(()) => {}
        }
    });
}
