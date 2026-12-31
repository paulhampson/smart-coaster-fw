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

//! UI-BOOT: every bootloader screen matches its reference image. BOOT-02.

mod common;

use common::golden::Golden;
use common::screens::NoPanel;
use smartcoaster_core::hmi::display_recorder::{DisplayMirror, Recorder};
use smartcoaster_shared_utils::bootloader_screens::BootloaderStatusMessage::{
    self, FirmwareInstalling, HoldButton, Starting, StartingApplication, TransferringFirmware,
    WaitingForFirmware,
};
use smartcoaster_shared_utils::bootloader_screens::{TransferProgress, draw_bootloader_screen};
use smartcoaster_test_macros::req;

fn transferring(transferred_chunks: usize, total_chunks: usize) -> BootloaderStatusMessage {
    TransferringFirmware(TransferProgress {
        transferred_chunks,
        total_chunks,
    })
}

#[test]
#[req("BOOT-02")]
fn bootloader_screens_match_their_references() {
    static MIRROR: DisplayMirror = DisplayMirror::new();
    let mut display = Recorder::graphics_mode(NoPanel, &MIRROR);
    let mut golden = Golden::new("bootloader");
    for (name, status) in [
        ("starting", Starting),
        ("hold-button", HoldButton),
        ("waiting-for-firmware", WaitingForFirmware),
        ("transferring-first", transferring(0, 850)),
        ("transferring", transferring(120, 850)),
        // The second line fills the display
        ("transferring-full-line", transferring(120, 1450)),
        // The largest image that fits is 2 MB
        ("transferring-largest", transferring(8191, 8192)),
        ("installing", FirmwareInstalling),
        ("starting-application", StartingApplication),
    ] {
        display.clear();
        draw_bootloader_screen(&mut display, &status).unwrap();
        display.flush().unwrap();
        golden.add(name, &MIRROR.read().unwrap());
    }
    golden.check();
}
