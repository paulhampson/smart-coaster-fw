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

//! A pretend coaster that does what a test tells it to.

#![allow(
    dead_code,
    reason = "each test program uses a different part of this module"
)]

pub mod stored;

use smartcoaster_on_target::device::{Device, Image, LogLine, Screen, UsbPort};
use smartcoaster_on_target::release::Release;
use smartcoaster_on_target::tool::{Announced, ToolResult};
use smartcoaster_on_target::update::{Images, Installed, Updates};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const BLANK: [u8; 128 * 64] = [0; 128 * 64];

#[derive(Default)]
pub struct Pretend {
    pub time: Duration,
    pub starts: usize,
    pub restarts: usize,
    pub sent: Vec<String>,
    /// What it logs, and at what time
    pub log: Vec<(Duration, LogLine)>,
    /// What it shows from a time on
    pub screens: Vec<(Duration, Vec<u8>)>,
    pub cannot_start: bool,
    pub recoveries: usize,
    pub cannot_recover: bool,
    /// The application's log is empty or was not found. What is in `log` comes from the bootloader
    pub is_silent: bool,
    /// Until this time, the display gets its pixels but does not show them
    pub display_is_off_until: Duration,
    /// What it gives for `rtc get`, from a time on. Without any, it is a minute before midnight
    pub clock: Vec<(Duration, &'static str)>,
    /// How many lines it gives for `log dump`
    pub records: usize,
}

impl Device for Pretend {
    fn start(&mut self) -> Result<(), String> {
        self.time = Duration::ZERO;
        self.starts += 1;
        if self.cannot_start {
            return Err("there is no probe".into());
        }
        Ok(())
    }

    fn restart(&mut self) -> Result<(), String> {
        self.restarts += 1;
        Ok(())
    }

    fn time(&self) -> Duration {
        self.time
    }

    fn pause(&mut self, time: Duration) -> Result<(), String> {
        self.time += time;
        Ok(())
    }

    fn send(&mut self, command: &str) -> Result<Vec<String>, String> {
        self.sent.push(command.into());
        match command {
            "status" => Ok(vec![
                "state=Monitoring substate=WaitingForActivity layout=1".into(),
            ]),
            _ if command.starts_with("rtc set ") => Ok(Vec::new()),
            "rtc get" => {
                let given = self.clock.iter().rev();
                let mut given = given.filter(|(from, _)| *from <= self.time);
                let now = given.next().map_or("2027-01-01T23:59:00", |(_, now)| *now);
                Ok(vec![now.into()])
            }
            "log dump" => Ok((0..self.records).map(|n| format!("record {n}")).collect()),
            _ => Err("refused: unknown-command".into()),
        }
    }

    fn screen(&mut self) -> Result<Option<Screen>, String> {
        let shown = self.screens.iter().rev();
        let mut shown = shown.filter(|(from, _)| *from <= self.time);
        Ok(shown.next().map(|(_, pixels)| Screen {
            pixels: pixels.clone(),
            is_on: self.time >= self.display_is_off_until,
        }))
    }

    fn log(&mut self) -> Vec<LogLine> {
        let now = self.time;
        let due = self.log.extract_if(.., |(time, _)| *time <= now);
        due.map(|(_, line)| line).collect()
    }

    fn has_logged(&self, _: Image) -> bool {
        !self.is_silent
    }

    fn start_with_button_pressed(&mut self) -> Result<(), String> {
        unimplemented!()
    }

    fn press_button(&mut self) -> Result<(), String> {
        unimplemented!()
    }

    fn release_button(&mut self) -> Result<(), String> {
        unimplemented!()
    }

    fn expect_restart(&mut self) {
        unimplemented!()
    }

    fn turn(&mut self, _: bool) -> Result<(), String> {
        unimplemented!()
    }

    fn bootloader_screen_memory(&mut self) -> Result<Vec<u8>, String> {
        unimplemented!()
    }

    fn usb_ports(&mut self) -> Result<Vec<UsbPort>, String> {
        unimplemented!()
    }

    fn open_usb_port(&mut self, _: &str) -> Result<(), String> {
        unimplemented!()
    }

    fn release(&self) -> Option<&Release> {
        None
    }

    fn updates(&mut self) -> Result<&mut dyn Updates, String> {
        Ok(self)
    }
}

impl Updates for Pretend {
    fn recover(&mut self) -> Result<(), String> {
        self.recoveries += 1;
        if self.cannot_recover {
            return Err("the flash is broken".into());
        }
        Ok(())
    }

    fn install(&mut self, _: Installed, _: Option<(u32, Vec<u8>)>) -> Result<(), String> {
        unimplemented!()
    }

    fn images(&self) -> &Images {
        unimplemented!()
    }

    fn restart_and_read(&mut self, _: &[(u32, usize)]) -> Result<Vec<Vec<u8>>, String> {
        unimplemented!()
    }

    fn previous_application_runs(&mut self) -> Result<bool, String> {
        unimplemented!()
    }

    fn never_confirms_count(&mut self) -> Result<Option<u32>, String> {
        unimplemented!()
    }

    fn start_tool(&mut self, _: &str, _: &[u8], _: Announced) -> Result<(), String> {
        unimplemented!()
    }

    fn tool_result(&mut self) -> Result<Option<ToolResult>, String> {
        unimplemented!()
    }

    fn stop_tool(&mut self) {
        unimplemented!()
    }
}

/// A folder that does not exist yet. Each test needs a name of its own.
pub fn new_folder(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = fs::remove_dir_all(&folder);
    folder
}
