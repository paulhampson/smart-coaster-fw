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

use defmt::{error, info, warn};
use sh1106::mode::GraphicsMode;

use crate::status_messaging::BootloaderStatusChannelSubscriber;
use smartcoaster_shared_utils::bootloader_screens::draw_bootloader_screen;

const DISPLAY_BRIGHTNESS: u8 = 255;

pub struct DisplayManager<DI>
where
    DI: sh1106::interface::DisplayInterface,
{
    display: GraphicsMode<DI>,
    status_subscriber: BootloaderStatusChannelSubscriber<'static>,
}

impl<DI> DisplayManager<DI>
where
    DI: sh1106::interface::DisplayInterface,
{
    pub fn new(
        mut display: GraphicsMode<DI>,
        status_subscriber: BootloaderStatusChannelSubscriber<'static>,
    ) -> Self {
        let _ = display.init().map_err(|_| error!("Failed to init display"));
        display.clear();
        let _ = display
            .flush()
            .map_err(|_| error!("Failed to flush display"));

        display
            .set_contrast(DISPLAY_BRIGHTNESS)
            .unwrap_or_else(|_| warn!("Failed to set display brightness"));

        Self {
            display,
            status_subscriber,
        }
    }
    pub async fn run(&mut self) {
        info!("Display manager running");

        loop {
            let new_state = self.status_subscriber.next_message_pure().await;

            self.display.clear();
            draw_bootloader_screen(&mut self.display, &new_state).unwrap();
            let _ = self
                .display
                .flush()
                .map_err(|_| error!("Failed to flush display"));
        }
    }
}
