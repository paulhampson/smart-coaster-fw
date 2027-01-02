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

//! The tests of updates. They replace the firmware, and the runner puts it back after each of them.

use super::WAITING;
use super::release::{
    BACK_ITEM, BRIGHTNESS_HIGH, DEVICE_AND_SYSTEM, MENU, SCREEN_LIMIT, START_LIMIT,
    UPDATE_MODE_STEPS, USB_LIMIT, find_port, wait_until_ready,
};
use crate::coaster::{Coaster, check_installed};
use crate::stored;
use crate::tool::{Announced, ToolResult};
use crate::update::{ACTIVE, Installed, STATE, STATE_SIZE, progress, progress_percent};
use std::time::Duration;

type Result<T = ()> = std::result::Result<T, String>;

/// Copying all pages took 55 s in a trial
const INSTALL_LIMIT: Duration = Duration::from_secs(90);
/// For the port of the bootloader of v2026.1.0. It needs the button to be held for about 4.6 s, not 2 s (BOOT-01)
const PREVIOUS_USB_LIMIT: Duration = Duration::from_secs(8);
/// The longest wait for a third of a transfer
const TRANSFER_LIMIT: Duration = Duration::from_secs(40);
/// The bootloader logs this for each chunk that it has received
const CHUNK_RECEIVED: &str = "Valid chunk data length";
const CHUNK: usize = 256;

/// Holds the button until update mode has started, and gives its serial port.
fn enter_update_mode(coaster: &mut Coaster) -> Result<String> {
    enter_update_mode_within(coaster, USB_LIMIT)
}

fn enter_update_mode_within(coaster: &mut Coaster, limit: Duration) -> Result<String> {
    coaster.restart_with_button_pressed()?;
    let port = find_port(coaster, limit)?;
    coaster.release_button()?;
    Ok(port.name)
}

/// Sends an image, which the coaster then installs.
fn send(coaster: &mut Coaster, port: &str, image: &[u8]) -> Result {
    let result = coaster.run_tool(port, image, Announced::Right)?;
    if !result.succeeded {
        return Err(format!("the tool failed: {}", result.message));
    }
    Ok(())
}

/// Sends an image, and waits until it runs. It must show the wait screen.
fn update(coaster: &mut Coaster, port: &str, image: &[u8]) -> Result {
    send(coaster, port, image)?;
    coaster.see(&WAITING, INSTALL_LIMIT)?;
    check_after_restart(coaster, image)
}

/// Restarts the coaster. The installed application must be this one, and must start.
fn check_after_restart(coaster: &mut Coaster, image: &[u8]) -> Result {
    coaster.restart_and_check_installed(image)?;
    coaster.see(&WAITING, START_LIMIT)
}

/// RT-04
pub fn from_previous_release(coaster: &mut Coaster) -> Result {
    let image = coaster.images()?.application;
    let data = stored::before_the_update();
    coaster.install(Installed::PreviousRelease, Some(data))?;
    wait_for_previous_application(coaster)?;

    let port = enter_update_mode_within(coaster, PREVIOUS_USB_LIMIT)?;
    send(coaster, &port, &image)?;
    coaster.see(&WAITING, INSTALL_LIMIT)?;

    let mut parts = vec![(ACTIVE, image.len())];
    parts.extend(stored::PARTS);
    let read = coaster.restart_and_read(&parts)?;
    let (installed, data) = read.split_first().ok_or("nothing was read")?;
    check_installed(installed, &image)?;
    if let Some(problem) = stored::problem(data) {
        return Err(problem);
    }
    check_menu(coaster)
}

fn wait_for_previous_application(coaster: &mut Coaster) -> Result {
    let end = coaster.time() + START_LIMIT;
    while !coaster.previous_application_runs()? {
        if coaster.time() > end {
            return Err("the application of the release before did not start within 5 s".into());
        }
        coaster.pause(Duration::from_millis(50))?;
    }
    Ok(())
}

/// The menu shows a stored setting, and does not offer update mode, which the old bootloader cannot start from there.
fn check_menu(coaster: &mut Coaster) -> Result {
    coaster.see(&WAITING, START_LIMIT)?;
    coaster.click()?;
    coaster.see(&MENU[0], SCREEN_LIMIT)?;
    coaster.turn(true)?;
    coaster.see(&MENU[DEVICE_AND_SYSTEM], SCREEN_LIMIT)?;
    coaster.click()?;
    coaster.see(&BRIGHTNESS_HIGH, SCREEN_LIMIT)?;
    for _ in 0..UPDATE_MODE_STEPS {
        coaster.turn(true)?;
    }
    coaster.see(&BACK_ITEM, SCREEN_LIMIT)
}

/// RT-05
pub fn refused_images(coaster: &mut Coaster) -> Result {
    let images = coaster.images()?;
    wait_until_ready(coaster)?;

    let port = enter_update_mode(coaster)?;
    let result = coaster.run_tool(&port, &images.never_confirms, Announced::TooLarge)?;
    check_refused(&result, "too large")?;
    if result.asked_for_chunk {
        return Err("the coaster asked for a part of an image that is too large".into());
    }

    let port = enter_update_mode(coaster)?;
    let result = coaster.run_tool(&port, &images.never_confirms, Announced::WrongHash)?;
    check_refused(&result, "rejected")?;
    coaster.see(&WAITING, INSTALL_LIMIT)?;
    check_after_restart(coaster, &images.application)
}

fn check_refused(result: &ToolResult, reason: &str) -> Result {
    let message = &result.message;
    if result.succeeded {
        return Err(format!("the tool did not report a failure: {message}"));
    }
    if !message.contains(reason) {
        return Err(format!("the tool reported another failure: {message}"));
    }
    Ok(())
}

/// RT-06
pub fn interrupted_transfer(coaster: &mut Coaster) -> Result {
    let image = coaster.images()?.application;
    // Works in the same way, and a comparison shows which of the two is installed
    let longer = [&image[..], &[0; 256]].concat();
    wait_until_ready(coaster)?;

    let port = enter_update_mode(coaster)?;
    send_a_third(coaster, &port, &longer)?;
    check_after_restart(coaster, &image)?;
    let port = enter_update_mode(coaster)?;
    update(coaster, &port, &longer)?;

    let port = enter_update_mode(coaster)?;
    send_a_third(coaster, &port, &image)?;
    coaster.stop_tool()?;
    update(coaster, &port, &image)
}

fn send_a_third(coaster: &mut Coaster, port: &str, image: &[u8]) -> Result {
    coaster.start_tool(port, image, Announced::Right)?;
    coaster.wait_for_messages(CHUNK_RECEIVED, image.len() / CHUNK / 3, TRANSFER_LIMIT)
}

/// RT-07
pub fn interrupted_installation(coaster: &mut Coaster) -> Result {
    const RESETS: usize = 10;
    const FIRST: Duration = Duration::from_secs(2);
    const BETWEEN: Duration = Duration::from_millis(4500);

    let image = coaster.images()?.application;
    coaster.install(Installed::PreviousApplication, None)?;
    wait_for_previous_application(coaster)?;
    let port = enter_update_mode(coaster)?;
    send(coaster, &port, &image)?;

    let mut percents = Vec::new();
    let mut last = 0;
    for reset in 1..=RESETS {
        coaster.pause(if reset == 1 { FIRST } else { BETWEEN })?;
        let read = coaster.restart_and_read(&[(STATE, STATE_SIZE)])?;
        let Some(steps) = progress(&read[0]) else {
            return Err(format!("the installation had ended before reset {reset}"));
        };
        if steps <= last {
            return Err(format!(
                "reset {reset} did not come during the installation, or its progress was lost"
            ));
        }
        last = steps;
        percents.push(format!("{}%", progress_percent(steps)));
    }
    let (last, others) = percents.split_last().ok_or("there was no reset")?;
    let others = others.join(", ");
    coaster.note(format!(
        "resets after {others} and {last} of the installation"
    ));
    coaster.see(&WAITING, INSTALL_LIMIT)?;
    check_after_restart(coaster, &image)
}

/// RT-08
pub fn rollback(coaster: &mut Coaster) -> Result {
    let images = coaster.images()?;
    wait_until_ready(coaster)?;
    let port = enter_update_mode(coaster)?;
    send(coaster, &port, &images.never_confirms)?;
    see_it_count(coaster)?;

    coaster.restart()?;
    coaster.see(&WAITING, INSTALL_LIMIT)?;
    check_after_restart(coaster, &images.application)
}

fn see_it_count(coaster: &mut Coaster) -> Result {
    let end = coaster.time() + INSTALL_LIMIT;
    let first = loop {
        if let Some(count) = coaster.never_confirms_count()? {
            break count;
        }
        if coaster.time() > end {
            return Err("the application that never confirms did not run".into());
        }
        coaster.pause(Duration::from_millis(100))?;
    };
    coaster.pause(Duration::from_secs(1))?;
    match coaster.never_confirms_count()? {
        Some(count) if count != first => Ok(()),
        _ => Err("the application that never confirms does not count".into()),
    }
}
