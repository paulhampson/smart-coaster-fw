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

//! What the bootloader shows. The code is here, not in the bootloader crate, so that it can be tested on a computer.

use crate::screen_text::draw_message_screen;
use core::fmt::Write;
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::DrawTarget;
use heapless::String;

#[derive(Clone, Debug, PartialEq)]
pub struct TransferProgress {
    pub transferred_chunks: usize,
    pub total_chunks: usize,
}

#[derive(Clone, PartialEq, Debug)]
pub enum BootloaderStatusMessage {
    Starting,
    HoldButton,
    WaitingForFirmware,
    TransferringFirmware(TransferProgress),
    FirmwareInstalling,
    StartingApplication,
}

pub fn draw_bootloader_screen<D: DrawTarget<Color = BinaryColor>>(
    display: &mut D,
    status: &BootloaderStatusMessage,
) -> Result<(), D::Error> {
    match status {
        BootloaderStatusMessage::Starting => draw_message_screen(display, "Bootloader starting"),
        BootloaderStatusMessage::HoldButton => {
            draw_message_screen(display, "Continue to hold button to enter update mode.")
        }
        BootloaderStatusMessage::WaitingForFirmware => draw_message_screen(
            display,
            "Waiting for new firmware transfer.\nFirmware loader can be started.",
        ),
        BootloaderStatusMessage::TransferringFirmware(progress) => {
            let mut progress_string = String::<128>::new();
            write!(
                progress_string,
                "Transferring firmware.\nCompleted {} of {} chunks",
                progress.transferred_chunks, progress.total_chunks
            )
            .unwrap();
            draw_message_screen(display, &progress_string)
        }
        BootloaderStatusMessage::FirmwareInstalling => {
            draw_message_screen(display, "Installing new firmware.\nPlease wait.")
        }
        // The application's first screen is the same
        BootloaderStatusMessage::StartingApplication => {
            draw_message_screen(display, "Starting up...")
        }
    }
}
