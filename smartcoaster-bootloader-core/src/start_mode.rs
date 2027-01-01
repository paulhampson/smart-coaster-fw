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

//! The choice between update mode and the application, each time that the coaster starts.

use crate::button_check::held_at_power_on;
use crate::logging::{error, info};
use core::convert::Infallible;
use embassy_boot::{BlockingFirmwareUpdater, State};
use embedded_hal::digital::InputPin;
use embedded_storage::nor_flash::NorFlash;

/// Returns true for update mode, which the application can ask for through the stored state. The button can ask for it too,
/// but not while a new image is waiting or has not been confirmed.
///
/// A request is cleared at once, so the next start is a normal one if nothing is installed.
pub async fn starts_update_mode<DFU: NorFlash, STATE: NorFlash>(
    updater: &mut BlockingFirmwareUpdater<'_, DFU, STATE>,
    button: &mut impl InputPin<Error = Infallible>,
    show_hold_prompt: impl FnOnce(),
) -> bool {
    match updater.get_state().expect("Unable to read the state") {
        State::DfuDetach => {
            info!("The application asked for update mode");
            if updater.mark_booted().is_err() {
                // Update mode still works, and can put the coaster right
                error!("Unable to clear the request");
            }
            true
        }
        State::Boot => held_at_power_on(button, show_hold_prompt).await,
        _ => false,
    }
}
