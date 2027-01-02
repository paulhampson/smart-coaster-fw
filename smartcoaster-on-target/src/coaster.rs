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

//! What a test does with the coaster.

use crate::bootloader_screen;
use crate::device::{Device, Image, Kind, Screen, UsbPort};
use crate::evidence::TestFiles;
use crate::reference::Reference;
use crate::release::Release;
use crate::runner::{Outcome, Test};
use crate::screen_png::difference;
use crate::tool::{Announced, ToolResult};
use crate::update::{ACTIVE, Images, Installed};
use smartcoaster_core::hmi::display_recorder::WIDTH;
use std::ops::Range;
use std::time::Duration;

/// How often the log and the screen are looked at.
const STEP: Duration = Duration::from_millis(20);

/// A reply with more lines is not kept whole. The history can have 43,500.
const LONGEST_KEPT: usize = 200;
/// How many lines of it are kept at each end.
const KEPT_ENDS: usize = 10;

/// What a call gives after the test has to stop. The reason is in the problems already.
const STOPPED: &str = "the test was stopped";

/// What was on the screen, and what was wanted.
struct Look {
    /// How many pixels were different
    count: usize,
    expected: Vec<u8>,
    screen: Screen,
}

fn look_at_bootloader(device: &mut dyn Device, expected: &[u8]) -> Result<Option<Look>, String> {
    let memory = device.bootloader_screen_memory()?;
    let closest = bootloader_screen::closest(&memory, expected);
    Ok(closest.map(|(count, pixels)| Look {
        count,
        expected: expected.into(),
        // The bootloader turns the display on and never off. It logs an error if that fails
        screen: Screen {
            pixels,
            is_on: true,
        },
    }))
}

/// Names the first byte that is not as in the image.
pub fn check_installed(installed: &[u8], image: &[u8]) -> Result<(), String> {
    let wrong = installed.iter().zip(image).position(|(a, b)| a != b);
    match wrong {
        None if installed.len() == image.len() => Ok(()),
        None => Err("part of the installed application was not read".into()),
        Some(offset) => Err(format!(
            "the installed application is wrong at {:#010x}",
            ACTIVE as usize + offset
        )),
    }
}

/// The coaster during one test. Each call also reads the log, and fails if the test has to stop.
pub struct Coaster<'a> {
    device: &'a mut dyn Device,
    files: TestFiles,
    test: &'a Test,
    problems: Vec<String>,
    notes: Vec<String>,
    /// How many screens were the same as their reference images
    matched: usize,
    is_stopped: bool,
    /// Which image runs, as far as the test has seen. Its log must have a message
    running: Image,
    /// Whether the log of each image can be read. That of other firmware cannot
    has_log: bool,
    /// The time before the last restart
    earlier: Duration,
    /// A part of a message that the test waits for, and how many were logged since
    awaited: Option<(&'static str, usize)>,
}

impl<'a> Coaster<'a> {
    pub(crate) fn new(device: &'a mut dyn Device, files: TestFiles, test: &'a Test) -> Self {
        Self {
            device,
            files,
            test,
            problems: Vec::new(),
            notes: Vec::new(),
            matched: 0,
            is_stopped: false,
            running: Image::Application,
            has_log: true,
            earlier: Duration::ZERO,
            awaited: None,
        }
    }

    /// The coaster's time since the test last started it.
    pub fn time(&self) -> Duration {
        self.device.time()
    }

    /// Adds a problem, which fails the test, and lets it go on.
    pub fn problem(&mut self, problem: String) {
        self.problems.push(problem);
    }

    /// Adds a line about what was measured to the results.
    pub fn note(&mut self, note: String) {
        self.notes.push(note);
    }

    /// Turns the coaster off and on, as far as that can be done. What was injected is gone, and what it stored is not. The
    /// time goes on.
    pub fn restart(&mut self) -> Result<(), String> {
        self.check()?;
        self.check_has_logged();
        self.files.command(self.time(), '>', "restart")?;
        let result = self.device.restart();
        self.running = Image::Application;
        self.check()?;
        result
    }

    /// One `name=value` pair from the reply to a command.
    pub fn value(&mut self, command: &str, name: &str) -> Result<String, String> {
        let reply = self.send(command)?.join(" ");
        let mut pairs = reply.split(' ').filter_map(|pair| pair.split_once('='));
        let pair = pairs.find(|(found, _)| *found == name);
        pair.map(|(_, value)| value.into())
            .ok_or(format!("no {name} in the reply to `{command}`: {reply}"))
    }

    pub fn pause(&mut self, time: Duration) -> Result<(), String> {
        self.pause_until(self.time() + time)
    }

    /// Waits until this long after the start.
    pub fn pause_until(&mut self, end: Duration) -> Result<(), String> {
        self.check()?;
        while let Some(left) = end.checked_sub(self.time()).filter(|left| !left.is_zero()) {
            let result = self.device.pause(left.min(STEP));
            // The log may say why the pause failed
            self.check()?;
            result?;
        }
        Ok(())
    }

    /// Sends a test command, and gives the data lines of its reply.
    pub fn send(&mut self, command: &str) -> Result<Vec<String>, String> {
        self.check()?;
        self.files.command(self.time(), '>', command)?;
        let result = self.device.send(command);
        let time = self.time();
        match &result {
            Ok(lines) => {
                let left_out = if lines.len() > LONGEST_KEPT {
                    KEPT_ENDS..lines.len() - KEPT_ENDS
                } else {
                    0..0
                };
                for (number, line) in lines.iter().enumerate() {
                    if number == left_out.start && !left_out.is_empty() {
                        let count = left_out.len();
                        self.files
                            .command(time, '<', format!("{count} lines left out"))?;
                    }
                    if !left_out.contains(&number) {
                        self.files.command(time, '<', line)?;
                    }
                }
            }
            Err(reason) => self.files.command(time, '<', reason)?,
        }
        self.check()?;
        result.map_err(|reason| format!("`{command}`: {reason}"))
    }

    /// The present screen, once there is a whole one.
    pub fn screen(&mut self) -> Result<Screen, String> {
        loop {
            if let Some(screen) = self.device.screen()? {
                return Ok(screen);
            }
            self.pause(STEP)?;
        }
    }

    /// Keeps the present screen with the evidence.
    pub fn save_screen(&mut self, name: &str) -> Result<(), String> {
        let screen = self.screen()?;
        self.files.screen(name, &screen.pixels)
    }

    /// Uses the button or the encoder, and waits for the screen that must follow.
    pub fn step(&mut self, command: &str, screen: &Reference) -> Result<(), String> {
        self.send(command)?;
        self.see(screen, Duration::from_secs(5))
    }

    /// Adds a line with how many screens were right.
    pub fn note_matches(&mut self) {
        self.note(format!("{} screens match their images", self.matched));
    }

    /// Waits for a screen, with the display on, until this long after the start. Keeps it, or the closest one, with the
    /// evidence.
    pub fn wait_for_screen(&mut self, wanted: &Reference, end: Duration) -> Result<(), String> {
        let screens = [wanted.screen()];
        self.wait_for_one_of(wanted.name, &screens, wanted.rows.clone(), end, end)
    }

    /// Like [`Self::wait_for_screen`], until this long from now.
    pub fn see(&mut self, wanted: &Reference, limit: Duration) -> Result<(), String> {
        let (screens, end) = ([wanted.screen()], self.time() + limit);
        self.wait_for_one_of(wanted.name, &screens, wanted.rows.clone(), end, limit)
    }

    /// Like [`Self::see`], for any of these screens.
    pub fn see_one_of(
        &mut self,
        name: &str,
        screens: &[Vec<u8>],
        limit: Duration,
    ) -> Result<(), String> {
        self.wait_for_one_of(name, screens, Reference::WHOLE, self.time() + limit, limit)
    }

    fn wait_for_one_of(
        &mut self,
        name: &str,
        wanted: &[Vec<u8>],
        rows: Range<usize>,
        end: Duration,
        limit: Duration,
    ) -> Result<(), String> {
        let compared = rows.start * WIDTH..rows.end * WIDTH;
        self.wait(name, end, limit, |device| {
            let Some(screen) = device.screen()? else {
                return Ok(None);
            };
            let different = |expected: &Vec<u8>| {
                let pairs = screen.pixels[compared.clone()]
                    .iter()
                    .zip(&expected[compared.clone()]);
                pairs.filter(|(a, e)| a != e).count()
            };
            let closest = wanted
                .iter()
                .map(|expected| (different(expected), expected));
            let (count, expected) = closest.min_by_key(|(count, _)| *count).expect("a screen");
            let expected = expected.clone();
            Ok(Some(Look {
                count,
                expected,
                screen,
            }))
        })?;
        self.running = Image::Application;
        self.has_log = true;
        Ok(())
    }

    /// Like [`Self::wait_for_screen`], for a screen of the bootloader.
    pub fn wait_for_bootloader_screen(
        &mut self,
        wanted: &Reference,
        end: Duration,
    ) -> Result<(), String> {
        let expected = wanted.screen();
        self.wait(wanted.name, end, end, |device| {
            look_at_bootloader(device, &expected)
        })
    }

    /// Like [`Self::wait_for_bootloader_screen`], until this long from now.
    pub fn see_bootloader_screen(
        &mut self,
        wanted: &Reference,
        limit: Duration,
    ) -> Result<(), String> {
        let (expected, end) = (wanted.screen(), self.time() + limit);
        self.wait(wanted.name, end, limit, |device| {
            look_at_bootloader(device, &expected)
        })
    }

    /// The bootloader must show this now.
    pub fn check_bootloader_screen(&mut self, wanted: &Reference) -> Result<(), String> {
        self.check()?;
        let time = self.time().as_secs_f64();
        let look = look_at_bootloader(self.device, &wanted.screen())?;
        if look.is_some_and(|look| look.count == 0) {
            return Ok(());
        }
        Err(format!("no {} screen at {time:.1} s", wanted.name))
    }

    fn wait(
        &mut self,
        name: &str,
        end: Duration,
        limit: Duration,
        mut look: impl FnMut(&mut dyn Device) -> Result<Option<Look>, String>,
    ) -> Result<(), String> {
        let mut closest: Option<Look> = None;
        loop {
            let look = look(self.device)?;
            if self.time() > end {
                break;
            }
            if let Some(look) = look {
                if look.count == 0 && look.screen.is_on {
                    self.matched += 1;
                    return self.files.screen(name, &look.screen.pixels);
                }
                if closest
                    .as_ref()
                    .is_none_or(|least| look.count < least.count)
                {
                    closest = Some(look);
                }
            }
            self.pause(STEP)?;
        }

        let detail = match closest {
            Some(look) => {
                let file = |kind| format!("{name}-{kind}");
                self.files.screen(&file("closest"), &look.screen.pixels)?;
                let difference = difference(&look.expected, &look.screen.pixels).to_png();
                self.files.png(&file("difference"), &difference)?;
                let display = if look.screen.is_on {
                    ""
                } else {
                    ", but the display was off"
                };
                format!(
                    "The closest screen had {} other pixels{display}",
                    look.count
                )
            }
            None => "No whole screen was read".into(),
        };
        let seconds = limit.as_secs_f64();
        Err(format!("no {name} screen within {seconds} s. {detail}"))
    }

    fn input(
        &mut self,
        name: &str,
        act: impl FnOnce(&mut dyn Device) -> Result<(), String>,
    ) -> Result<(), String> {
        self.check()?;
        self.files.command(self.time(), '>', name)?;
        act(self.device)
    }

    /// Presses the button for a moment.
    pub fn click(&mut self) -> Result<(), String> {
        const TIME: Duration = Duration::from_millis(50);
        self.input("press the button", |device| device.press_button())?;
        self.pause(TIME)?;
        self.release_button()?;
        self.pause(TIME)
    }

    /// Like [`Self::click`], where the press makes the application restart into the bootloader.
    pub fn click_to_restart(&mut self) -> Result<(), String> {
        self.read_last_log();
        self.check()?;
        self.device.expect_restart();
        self.running = Image::Bootloader;
        self.click()
    }

    pub fn release_button(&mut self) -> Result<(), String> {
        self.input("release the button", |device| device.release_button())
    }

    /// Turns the encoder by one step.
    pub fn turn(&mut self, clockwise: bool) -> Result<(), String> {
        let name = if clockwise {
            "turn clockwise"
        } else {
            "turn anticlockwise"
        };
        self.input(name, |device| device.turn(clockwise))?;
        self.pause(Duration::from_millis(100))
    }

    /// Restarts the coaster with the button pressed. The time starts again.
    pub fn restart_with_button_pressed(&mut self) -> Result<(), String> {
        self.check()?;
        self.read_last_log();
        self.check()?;
        let name = "restart with the button pressed";
        self.files.command(self.time(), '>', name)?;
        self.earlier += self.time();
        self.running = Image::Bootloader;
        let started = self.device.start_with_button_pressed();
        started.map_err(|reason| format!("the coaster did not start: {reason}"))
    }

    /// The serial ports on USB with these IDs.
    pub fn usb_ports(&mut self, id: (u16, u16)) -> Result<Vec<UsbPort>, String> {
        self.check()?;
        let mut ports = self.device.usb_ports()?;
        ports.retain(|port| port.id == id);
        Ok(ports)
    }

    pub fn open_usb_port(&mut self, name: &str) -> Result<(), String> {
        self.input(&format!("open {name}"), |device| device.open_usb_port(name))
    }

    /// The images to install.
    pub fn images(&mut self) -> Result<Images, String> {
        Ok(self.device.updates()?.images().clone())
    }

    /// Writes other firmware to the coaster, and starts it. Erases what was stored, and stores `data` at an address in flash.
    pub fn install(&mut self, what: Installed, data: Option<(u32, Vec<u8>)>) -> Result<(), String> {
        self.check()?;
        self.files
            .command(self.time(), '>', format!("install {what:?}"))?;
        self.device.updates()?.install(what, data)?;
        self.device.restart()?;
        self.running = Image::Application;
        self.has_log = false;
        self.check()
    }

    /// Restarts the coaster, and reads these parts of flash before the bootloader has done anything.
    pub fn restart_and_read(&mut self, parts: &[(u32, usize)]) -> Result<Vec<Vec<u8>>, String> {
        self.check()?;
        self.read_last_log();
        self.files
            .command(self.time(), '>', "restart and read flash")?;
        let read = self.device.updates()?.restart_and_read(parts);
        self.running = Image::Bootloader;
        self.check()?;
        read
    }

    /// Restarts the coaster, and compares the installed application with this one, byte for byte.
    pub fn restart_and_check_installed(&mut self, image: &[u8]) -> Result<(), String> {
        let read = self.restart_and_read(&[(ACTIVE, image.len())])?;
        check_installed(&read[0], image)
    }

    pub fn previous_application_runs(&mut self) -> Result<bool, String> {
        self.check()?;
        self.device.updates()?.previous_application_runs()
    }

    pub fn never_confirms_count(&mut self) -> Result<Option<u32>, String> {
        self.check()?;
        let count = self.device.updates()?.never_confirms_count()?;
        if count.is_some() {
            self.has_log = false;
        }
        Ok(count)
    }

    /// Starts the command-line tool, and does not wait for it.
    pub fn start_tool(
        &mut self,
        port: &str,
        image: &[u8],
        announced: Announced,
    ) -> Result<(), String> {
        self.check()?;
        let size = image.len();
        let command = format!("send {size} bytes to {port}, announced: {announced:?}");
        self.files.command(self.time(), '>', command)?;
        self.device.updates()?.start_tool(port, image, announced)
    }

    pub fn stop_tool(&mut self) -> Result<(), String> {
        self.files.command(self.time(), '>', "stop the tool")?;
        self.device.updates()?.stop_tool();
        Ok(())
    }

    /// Runs the command-line tool until it ends. The time limit of the test ends the wait too.
    pub fn run_tool(
        &mut self,
        port: &str,
        image: &[u8],
        announced: Announced,
    ) -> Result<ToolResult, String> {
        self.start_tool(port, image, announced)?;
        loop {
            if let Some(result) = self.device.updates()?.tool_result()? {
                self.files.command(self.time(), '<', &result.message)?;
                return Ok(result);
            }
            self.pause(STEP)?;
        }
    }

    /// Waits until this many messages with this text have been logged from now on.
    pub fn wait_for_messages(
        &mut self,
        text: &'static str,
        count: usize,
        limit: Duration,
    ) -> Result<(), String> {
        let end = self.time() + limit;
        self.check()?;
        self.awaited = Some((text, 0));
        loop {
            self.pause(STEP)?;
            let found = self.awaited.map_or(0, |(_, found)| found);
            if found >= count {
                return Ok(());
            }
            if self.time() > end {
                let seconds = limit.as_secs_f64();
                return Err(format!(
                    "{found} and not {count} messages with {text:?} within {seconds} s"
                ));
            }
        }
    }

    /// What the tested files should be.
    pub fn release(&self) -> Result<&Release, String> {
        let release = self.device.release();
        release.ok_or("these are not the files of a release".into())
    }

    /// Reads the log, and checks the time limit.
    fn check(&mut self) -> Result<(), String> {
        self.read_log();
        if !self.is_stopped && self.earlier + self.time() > self.test.limit {
            let limit = self.test.limit.as_secs_f64();
            self.problems
                .push(format!("the test took longer than {limit} s"));
            self.is_stopped = true;
        }
        if self.is_stopped {
            return Err(STOPPED.into());
        }
        Ok(())
    }

    fn read_log(&mut self) {
        for line in self.device.log() {
            if let Err(problem) = self.files.log(&line) {
                self.problems.push(problem);
            }
            if let Some((text, count)) = &mut self.awaited
                && line.text.contains(*text)
            {
                *count += 1;
            }
            let is_expected = |part: &&str| line.text.contains(*part);
            match line.kind {
                Kind::Error if !self.test.expected_errors.iter().any(is_expected) => {
                    self.problems
                        .push(format!("error in the log: {}", line.text));
                }
                Kind::Fault => {
                    self.problems.push(line.text);
                    self.is_stopped = true;
                }
                Kind::Error | Kind::Message => {}
            }
        }
    }

    /// Reads what the firmware logs last, before the test ends or restarts the coaster.
    fn read_last_log(&mut self) {
        // Time for it to arrive
        const LAST_LOG: Duration = Duration::from_millis(100);
        let _ = self.device.pause(LAST_LOG);
        self.read_log();
        self.check_has_logged();
    }

    fn check_has_logged(&mut self) {
        if self.has_log && !self.device.has_logged(self.running) {
            // Every start logs something, so the log was not found, or the firmware was built without it
            let image = match self.running {
                Image::Application => "application",
                Image::Bootloader => "bootloader",
            };
            let problem = format!("the {image} logged nothing, so its errors cannot be seen");
            // A test can start the same image more than once
            if !self.problems.contains(&problem) {
                self.problems.push(problem);
            }
        }
    }

    /// Gives the outcome, once the test has ended with this result.
    pub(crate) fn finish(mut self, result: Result<(), String>) -> Outcome {
        let _ = self.check();
        let was_stopped = self.is_stopped;
        self.read_last_log();
        if let Err(problem) = result
            && !was_stopped
        {
            self.problems.insert(0, problem);
        }
        Outcome {
            id: self.test.id,
            name: self.test.name,
            time: self.earlier + self.device.time(),
            problems: self.problems,
            notes: self.notes,
        }
    }
}
