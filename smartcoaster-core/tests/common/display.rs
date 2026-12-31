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

//! A fake display, and what the display manager needs to run on it.
//!
//! It uses `static`s, so each test program that needs it holds one test.

use core::convert::Infallible;
use embassy_sync::pubsub::PubSubChannel;
use sh1106::displayrotation::DisplayRotation;
use sh1106::displaysize::DisplaySize;
use sh1106::interface::DisplayInterface;
use sh1106::mode::GraphicsMode;
use sh1106::mode::displaymode::DisplayModeTrait;
use sh1106::properties::DisplayProperties;
use smartcoaster_core::application::messaging::ApplicationChannel;
use smartcoaster_core::hmi::display::DisplayManager;
use smartcoaster_core::hmi::messaging::UiActionChannel;
use smartcoaster_core::hmi::screens::settings_screens::about::BuildInfo;
use smartcoaster_core::storage::settings::SettingsAccessor;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub static APPLICATION: ApplicationChannel = PubSubChannel::new();
pub static REQUESTS: UiActionChannel = PubSubChannel::new();
pub static BUILD_INFO: BuildInfo = BuildInfo {
    package_version: "2026.2.0",
    version: "1.2.3",
    bootloader_version: None,
    repository: "https://example.com/repository",
    license: "GPL-3.0",
    git_tags: None,
    git_commit_hash_short: None,
    git_dirty: None,
};

pub const FRAME_BYTES: usize = 128 * 64 / 8;
pub const SET_CONTRAST: u8 = 0x81;

/// What the display was last sent. A clone is another handle to the same display.
#[derive(Clone, Default)]
pub struct Panel {
    pub contrast: Rc<Cell<u8>>,
    data: Rc<RefCell<Vec<u8>>>,
}

impl Panel {
    pub fn frame(&self) -> Vec<u8> {
        let data = self.data.borrow();
        assert_eq!(data.len() % FRAME_BYTES, 0, "part of a frame");
        data[data.len() - FRAME_BYTES..].to_vec()
    }

    /// How many frames have been sent.
    pub fn frames(&self) -> usize {
        self.data.borrow().len() / FRAME_BYTES
    }

    pub fn is_blank(&self) -> bool {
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

/// A display manager that draws on the panel.
pub async fn display_manager<'a, SA: SettingsAccessor>(
    panel: &Panel,
    settings: &'a SA,
) -> DisplayManager<'a, Panel, SA> {
    let display = GraphicsMode::new(DisplayProperties::new(
        panel.clone(),
        DisplaySize::Display128x64,
        DisplayRotation::Rotate0,
    ));
    DisplayManager::new(
        display,
        APPLICATION.subscriber().unwrap(),
        REQUESTS.publisher().unwrap(),
        settings,
        &BUILD_INFO,
    )
    .await
}
