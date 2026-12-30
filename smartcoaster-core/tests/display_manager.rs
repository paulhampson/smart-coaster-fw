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

//! The display manager on a fake display: stored brightness and timeout are used. SET-06, SET-07.
//!
//! One test only, because the time is shared through a `static`.

mod common;

use common::{MemorySettings, run_slowly, wait_ms};
use core::convert::Infallible;
use embassy_futures::select::select;
use embassy_sync::pubsub::PubSubChannel;
use sh1106::displayrotation::DisplayRotation;
use sh1106::displaysize::DisplaySize;
use sh1106::interface::DisplayInterface;
use sh1106::mode::GraphicsMode;
use sh1106::mode::displaymode::DisplayModeTrait;
use sh1106::properties::DisplayProperties;
use smartcoaster_core::application::application_state::ApplicationState;
use smartcoaster_core::application::messaging::{
    ApplicationChannel, ApplicationData, ApplicationMessage,
};
use smartcoaster_core::hmi::display::DisplayManager;
use smartcoaster_core::hmi::messaging::{HmiMessage, UiActionChannel};
use smartcoaster_core::hmi::rotary_encoder::Direction;
use smartcoaster_core::hmi::screens::settings_screens::about::BuildInfo;
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_test_macros::req;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

static APPLICATION: ApplicationChannel = PubSubChannel::new();
static REQUESTS: UiActionChannel = PubSubChannel::new();
static BUILD_INFO: BuildInfo = BuildInfo {
    name: "coaster",
    version: "1.2.3",
    repository: "https://example.com/repository",
    license: "GPL-3.0",
    git_version: None,
    git_commit_hash_short: None,
    git_dirty: None,
};

const FRAME_BYTES: usize = 128 * 64 / 8;
const SET_CONTRAST: u8 = 0x81;

/// What the display was last sent. A clone is another handle to the same display.
#[derive(Clone, Default)]
struct Panel {
    contrast: Rc<Cell<u8>>,
    data: Rc<RefCell<Vec<u8>>>,
}

impl Panel {
    fn frame(&self) -> Vec<u8> {
        let data = self.data.borrow();
        assert_eq!(data.len() % FRAME_BYTES, 0, "part of a frame");
        data[data.len() - FRAME_BYTES..].to_vec()
    }

    fn is_blank(&self) -> bool {
        self.frame().iter().all(|byte| *byte == 0)
    }
}

impl DisplayInterface for Panel {
    type Error = Infallible;

    fn init(&mut self) -> Result<(), Infallible> {
        Ok(())
    }

    fn send_commands(&mut self, command: &[u8]) -> Result<(), Infallible> {
        if let [SET_CONTRAST, value] = command {
            self.contrast.set(*value);
        }
        Ok(())
    }

    fn send_data(&mut self, data: &[u8]) -> Result<(), Infallible> {
        self.data.borrow_mut().extend(data);
        Ok(())
    }
}

#[test]
#[req("SET-06", "SET-07")]
fn stored_brightness_and_timeout_are_used() {
    let panel = Panel::default();
    let display = GraphicsMode::new(DisplayProperties::new(
        panel.clone(),
        DisplaySize::Display128x64,
        DisplayRotation::Rotate0,
    ));
    let settings = &MemorySettings::with(&[
        (
            SettingsAccessorId::SystemDisplayBrightness,
            SettingValue::SmallUInt(77),
        ),
        (
            SettingsAccessorId::DisplayTimeoutMinutes,
            SettingValue::SmallUInt(1),
        ),
    ]);

    run_slowly(async {
        let mut manager = DisplayManager::new(
            display,
            APPLICATION.subscriber().unwrap(),
            REQUESTS.publisher().unwrap(),
            &settings,
            &BUILD_INFO,
        )
        .await;
        assert_eq!(panel.contrast.get(), 77);
        assert!(panel.is_blank());

        let application = APPLICATION.publisher().unwrap();
        select(manager.run(), async {
            wait_ms(1000).await;
            assert!(!panel.is_blank());
            let start_up = panel.frame();

            let about = ApplicationMessage::ApplicationStateUpdate(ApplicationState::AboutScreen);
            application.publish(about).await;
            wait_ms(1000).await;
            assert!(!panel.is_blank());
            assert!(panel.frame() != start_up, "the screen did not change");

            // Goes blank a minute after the last activity
            wait_ms(58_000).await;
            assert!(!panel.is_blank());
            wait_ms(2_000).await;
            assert!(panel.is_blank());

            let turn = HmiMessage::EncoderUpdate(Direction::Clockwise);
            application
                .publish(ApplicationMessage::HmiInput(turn))
                .await;
            wait_ms(1000).await;
            assert!(!panel.is_blank());

            let brighter = ApplicationData::DisplayBrightness(255);
            application
                .publish(ApplicationMessage::ApplicationDataUpdate(brighter))
                .await;
            wait_ms(1000).await;
            assert_eq!(panel.contrast.get(), 255);
            assert_eq!(
                settings.value(SettingsAccessorId::SystemDisplayBrightness),
                Some(SettingValue::SmallUInt(255))
            );
        })
        .await;
    });
}
