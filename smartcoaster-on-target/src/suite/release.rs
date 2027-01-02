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

//! The tests of the files of a release. They need only the debug probe and USB.

use super::WAITING;
use crate::coaster::Coaster;
use crate::device::UsbPort;
use crate::reference::Reference;
use std::time::Duration;

type Result<T = ()> = std::result::Result<T, String>;

pub(super) const START_LIMIT: Duration = Duration::from_secs(5);
/// For a screen to follow an input
pub(super) const SCREEN_LIMIT: Duration = Duration::from_secs(1);

macro_rules! reference {
    ($name:literal, $file:literal) => {
        Reference {
            name: $name,
            png: include_bytes!(concat!(
                "../../../smartcoaster-core/tests/golden/",
                $file,
                ".png"
            )),
            rows: Reference::WHOLE,
        }
    };
}

/// The first page of the menu, with each of its items highlighted
pub(super) const MENU: [Reference; 4] = [
    reference!("drink-monitoring", "menu/settings-drink-monitoring"),
    reference!("device-and-system", "menu/settings-device-and-system"),
    reference!("about", "menu/settings-about"),
    reference!("exit", "menu/settings-exit"),
];
pub(super) const DEVICE_AND_SYSTEM: usize = 1;
const ABOUT: usize = 2;

/// The first item of Device & System, as it is with no stored settings
const FIRST_DEVICE_ITEM: Reference =
    reference!("led-brightness", "menu/device-led-brightness-medium");
const UPDATE_MODE_ITEM: Reference = reference!("update-mode-item", "menu/device-update-mode");
/// The first item with a stored setting, and the one in the place of update mode if the bootloader is too old for it
pub(super) const BRIGHTNESS_HIGH: Reference = reference!(
    "device-led-brightness-high",
    "menu/device-led-brightness-high"
);
pub(super) const BACK_ITEM: Reference = reference!(
    "device-back-old-bootloader",
    "menu/device-back-old-bootloader"
);
/// Its place in Device & System
pub(super) const UPDATE_MODE_STEPS: usize = 10;
const UPDATE_MODE_NO: Reference = reference!("update-mode-no", "settings/update-mode-no");
const UPDATE_MODE_YES: Reference = reference!("update-mode-yes", "settings/update-mode-yes");

const HOLD_BUTTON: Reference = reference!("hold-button", "bootloader/hold-button");
const UPDATE_MODE: Reference =
    reference!("waiting-for-firmware", "bootloader/waiting-for-firmware");

/// Waits for the wait screen, and until the coaster takes input. It ignores a button that is already pressed when it first
/// reads it, which is about when the screen appears (DR-0029).
pub(super) fn wait_until_ready(coaster: &mut Coaster) -> Result {
    coaster.wait_for_screen(&WAITING, START_LIMIT)?;
    coaster.pause(Duration::from_millis(100))
}

/// RT-01
pub fn identity(coaster: &mut Coaster) -> Result {
    let release = coaster.release()?;
    let about = release.about_screens();
    let wrong_files = release.wrong_files.iter();
    let wrong_files = wrong_files.map(|file| format!("{file} is not the file in SHA256SUMS"));
    let wrong_files: Vec<_> = wrong_files.collect();

    // A wrong file is the better explanation for a coaster that does not start
    let started = wait_until_ready(coaster);
    if !wrong_files.is_empty() {
        return Err(wrong_files.join("; "));
    }

    started?;
    coaster.click()?;
    coaster.see(&MENU[0], SCREEN_LIMIT)?;
    for item in &MENU[1..=ABOUT] {
        coaster.turn(true)?;
        coaster.see(item, SCREEN_LIMIT)?;
    }
    coaster.click()?;
    coaster.see_one_of("about", &about, SCREEN_LIMIT)
}

/// RT-02
pub fn use_for_5_minutes(coaster: &mut Coaster) -> Result {
    const VISITS: u32 = 10;
    const PERIOD: Duration = Duration::from_secs(30);

    wait_until_ready(coaster)?;
    for visit in 1..=VISITS {
        coaster.click()?;
        coaster.see(&MENU[0], SCREEN_LIMIT)?;
        scroll(coaster, true)?;
        scroll(coaster, false)?;
        scroll(coaster, true)?;
        coaster.click()?;
        coaster.see(&WAITING, SCREEN_LIMIT)?;
        coaster.pause_until(PERIOD * visit)?;
    }
    Ok(())
}

/// Goes over the whole page, from its first item to the last or back.
fn scroll(coaster: &mut Coaster, down: bool) -> Result {
    let last = MENU.len() - 1;
    for i in 1..=last {
        coaster.turn(down)?;
        coaster.see(&MENU[if down { i } else { last - i }], SCREEN_LIMIT)?;
    }
    Ok(())
}

/// Holds the button from the start until update mode has started. The requirement is 2 s, give or take 0.2 s here.
fn hold_button(coaster: &mut Coaster) -> Result {
    coaster.restart_with_button_pressed()?;
    coaster.wait_for_bootloader_screen(&HOLD_BUTTON, SCREEN_LIMIT)?;
    coaster.pause_until(Duration::from_millis(1800))?;
    coaster.check_bootloader_screen(&HOLD_BUTTON)?;
    coaster.wait_for_bootloader_screen(&UPDATE_MODE, Duration::from_millis(2200))?;
    coaster.release_button()
}

/// RT-03
pub fn enter_update_mode(coaster: &mut Coaster) -> Result {
    coaster.wait_for_screen(&WAITING, START_LIMIT)?;
    hold_button(coaster)?;
    coaster.pause_until(Duration::from_secs(4))?;
    coaster.check_bootloader_screen(&UPDATE_MODE)?;

    coaster.restart_with_button_pressed()?;
    coaster.wait_for_bootloader_screen(&HOLD_BUTTON, SCREEN_LIMIT)?;
    coaster.pause_until(Duration::from_secs(1))?;
    coaster.release_button()?;
    coaster.wait_for_screen(&WAITING, START_LIMIT)?;

    choose_update_mode(coaster)?;
    coaster.restart()?;
    coaster.see(&WAITING, START_LIMIT)
}

/// Starts update mode from the menu. The coaster restarts by itself for that.
fn choose_update_mode(coaster: &mut Coaster) -> Result {
    coaster.click()?;
    coaster.see(&MENU[0], SCREEN_LIMIT)?;
    coaster.turn(true)?;
    coaster.see(&MENU[DEVICE_AND_SYSTEM], SCREEN_LIMIT)?;
    coaster.click()?;
    coaster.see(&FIRST_DEVICE_ITEM, SCREEN_LIMIT)?;
    for _ in 0..UPDATE_MODE_STEPS {
        coaster.turn(true)?;
    }
    coaster.see(&UPDATE_MODE_ITEM, SCREEN_LIMIT)?;
    coaster.click()?;
    coaster.see(&UPDATE_MODE_NO, SCREEN_LIMIT)?;
    coaster.turn(true)?;
    coaster.see(&UPDATE_MODE_YES, SCREEN_LIMIT)?;
    coaster.click_to_restart()?;
    coaster.see_bootloader_screen(&UPDATE_MODE, START_LIMIT)
}

/// The bootloader's VID and PID, and what it calls itself
const USB_ID: (u16, u16) = (0x1209, 0x4004);
const USB_MANUFACTURER: &str = "SmartCoaster";
const USB_PRODUCT: &str = "SmartCoaster Bootloader";
pub(super) const USB_LIMIT: Duration = Duration::from_secs(5);
const USB_STEP: Duration = Duration::from_millis(50);

/// RT-09
pub fn usb_identity(coaster: &mut Coaster) -> Result {
    let (vendor, product) = USB_ID;
    let id = format!("USB IDs {vendor:04x}:{product:04x}");

    // The port of an earlier start must not be taken for the one of this start
    coaster.wait_for_screen(&WAITING, START_LIMIT)?;
    let end = coaster.time() + USB_LIMIT;
    while !coaster.usb_ports(USB_ID)?.is_empty() {
        if coaster.time() > end {
            return Err(format!(
                "there is a serial port with {id} while the application runs"
            ));
        }
        coaster.pause(USB_STEP)?;
    }

    hold_button(coaster)?;
    let port = find_port(coaster, USB_LIMIT)?;
    check_names(&port)
}

/// Waits for the bootloader's port, and until it can be opened.
pub(super) fn find_port(coaster: &mut Coaster, limit: Duration) -> Result<UsbPort> {
    let (vendor, product) = USB_ID;
    let id = format!("USB IDs {vendor:04x}:{product:04x}");
    let seconds = limit.as_secs();
    let end = coaster.time() + limit;
    let port = loop {
        let mut ports = coaster.usb_ports(USB_ID)?;
        if ports.len() > 1 {
            return Err(format!("there are {} serial ports with {id}", ports.len()));
        }
        if let Some(port) = ports.pop() {
            break port;
        }
        if coaster.time() > end {
            return Err(format!("no serial port with {id} within {seconds} s"));
        }
        coaster.pause(USB_STEP)?;
    };
    // The computer may need a moment before it lets anyone open a new port
    while let Err(reason) = coaster.open_usb_port(&port.name) {
        if coaster.time() > end {
            let name = &port.name;
            return Err(format!("{name} did not open within {seconds} s: {reason}"));
        }
        coaster.pause(USB_STEP)?;
    }
    Ok(port)
}

fn check_names(port: &UsbPort) -> Result {
    for (kind, name, wanted) in [
        ("manufacturer", &port.manufacturer, USB_MANUFACTURER),
        ("product", &port.product, USB_PRODUCT),
    ] {
        let name = name.as_deref().unwrap_or_default();
        if name != wanted {
            return Err(format!("the USB {kind} is {name:?}, not {wanted:?}"));
        }
    }
    Ok(())
}
