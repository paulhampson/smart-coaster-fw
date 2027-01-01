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

//! XFR, in part: the choice between update mode and the application when the coaster starts. BOOT-01, BOOT-09.

#[allow(dead_code, unused_imports, reason = "transfer.rs uses the rest")]
mod common;
mod released;

use common::{Coaster, CoasterResult, UpdateMode, perfect_link, transfer};
use core::convert::Infallible;
use core::pin::pin;
use core::task::{Context, Poll, Waker};
use embassy_boot::{BlockingFirmwareUpdater, State};
use embassy_time::{Duration, MockDriver};
use embedded_hal::digital::{ErrorType, InputPin};
use smartcoaster_bootloader_core::start_mode::starts_update_mode;
use smartcoaster_bootloader_sim::{RamFlash, STATE_WRITE_SIZE};
use smartcoaster_messages::custom_data_types::VersionNumber;
use smartcoaster_test_macros::req;

const OLD: &[u8] = b"old firmware";
const NEW: &[u8] = &[7; 5000];

/// A button that is held all the time, or never.
struct Button {
    held: bool,
}

impl ErrorType for Button {
    type Error = Infallible;
}

impl InputPin for Button {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        Ok(!self.held)
    }

    fn is_low(&mut self) -> Result<bool, Infallible> {
        Ok(self.held)
    }
}

/// Does something with the real updater, on the flash of this coaster.
fn with_state<R>(
    coaster: &Coaster,
    action: impl FnOnce(&mut BlockingFirmwareUpdater<'_, RamFlash, RamFlash>) -> R,
) -> R {
    let mut aligned = [0; STATE_WRITE_SIZE];
    action(&mut BlockingFirmwareUpdater::new(
        coaster.updater_config(),
        &mut aligned,
    ))
}

/// As the application does when the user chooses Update Mode.
fn ask_for_update_mode(coaster: &Coaster) {
    with_state(coaster, |updater| updater.mark_dfu().unwrap());
}

fn state(coaster: &Coaster) -> State {
    with_state(coaster, |updater| updater.get_state().unwrap())
}

/// Turns the coaster on. Returns whether the bootloader chooses update mode, and how often it asks to hold the button.
fn turn_on(coaster: &Coaster, held: bool) -> (bool, usize) {
    let mut prompts = 0;
    let chosen = with_state(coaster, |updater| {
        let mut button = Button { held };
        let mut choice = pin!(starts_update_mode(updater, &mut button, || prompts += 1));
        for _ in 0..10_000 {
            let mut context = Context::from_waker(Waker::noop());
            if let Poll::Ready(chosen) = choice.as_mut().poll(&mut context) {
                return chosen;
            }
            MockDriver::get().advance(Duration::from_millis(1));
        }
        panic!("no choice");
    });
    (chosen, prompts)
}

#[test]
#[req("BOOT-09")]
fn the_application_can_ask_for_update_mode() {
    for held in [false, true] {
        let coaster = Coaster::running(OLD);
        ask_for_update_mode(&coaster);
        assert_eq!(turn_on(&coaster, held), (true, 0));

        let result = transfer(&coaster, NEW, perfect_link);
        assert_eq!(result.coaster, CoasterResult::Finished);
        coaster.assert_starts(NEW, "after the update");
        assert_eq!(turn_on(&coaster, false), (false, 0));
    }
}

#[test]
#[req("BOOT-09")]
fn turning_the_power_off_and_on_leaves_update_mode() {
    let coaster = Coaster::running(OLD);
    ask_for_update_mode(&coaster);
    assert!(turn_on(&coaster, false).0);
    assert_eq!(state(&coaster), State::Boot);
    assert_eq!(turn_on(&coaster, false), (false, 0));
    coaster.assert_starts(OLD, "after nothing was installed");

    // The same after a transfer that stopped part-way
    ask_for_update_mode(&coaster);
    assert!(turn_on(&coaster, false).0);
    UpdateMode::start(&coaster, VersionNumber::new(0, 0, 0)).interrupted_session(NEW, 1500);
    assert_eq!(turn_on(&coaster, false), (false, 0));
    coaster.assert_starts(OLD, "after an interrupted update");
}

#[test]
#[req("BOOT-01")]
fn without_a_request_the_button_decides() {
    let coaster = Coaster::running(OLD);
    assert_eq!(turn_on(&coaster, false), (false, 0));
    assert_eq!(turn_on(&coaster, true), (true, 1));
    assert_eq!(turn_on(&coaster, false), (false, 0));
}

/// A new image is waiting, and must be swapped in whatever the button does.
#[test]
#[req("BOOT-01", "BOOT-06")]
fn a_finished_update_goes_on_even_if_the_button_is_held() {
    let coaster = Coaster::running(OLD);
    transfer(&coaster, NEW, perfect_link);
    assert_eq!(state(&coaster), State::Swap);
    assert_eq!(turn_on(&coaster, true), (false, 0));
    coaster.assert_starts(NEW, "after the update");
}
