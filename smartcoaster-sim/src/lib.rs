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

//! The host's end of the test command interface, and a way to start a simulated coaster.

use serialport::TTYPort;
use smartcoaster_core::hmi::display_recorder::{HEIGHT, WIDTH};
use smartcoaster_core::test_cli::{Reply, format_request, parse_reply};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// How long the coaster may send nothing before a request is sent again.
pub const SEND_AGAIN: Duration = Duration::from_secs(1);
/// A simulated hour takes a second or two.
const TIME_LIMIT: Duration = Duration::from_secs(120);

/// The commands of one coaster, over its serial port.
pub struct Commands {
    port: TTYPort,
    sequence: u32,
    received: Vec<u8>,
    /// How long a command may take in all.
    pub time_limit: Duration,
    /// How long the coaster may send nothing before the request is sent again.
    pub send_again: Duration,
    /// How many requests were sent again.
    pub repeats: u32,
}

#[derive(Debug, PartialEq)]
pub enum Failure {
    /// The coaster refused, and gave this reason
    Refused(String),
    /// The connection closed
    Closed,
    TimedOut,
}

impl Commands {
    pub fn open(path: &Path) -> serialport::Result<Self> {
        let port = serialport::new(path.to_string_lossy(), 115_200)
            .timeout(Duration::from_millis(100))
            .open_native()?;
        Ok(Self {
            port,
            sequence: 0,
            received: Vec::new(),
            time_limit: TIME_LIMIT,
            send_again: SEND_AGAIN,
            repeats: 0,
        })
    }

    /// Sends a command, and gives the data lines of its reply.
    pub fn send(&mut self, command: &str) -> Result<Vec<String>, Failure> {
        self.sequence += 1;
        let started = Instant::now();
        let mut damaged = false;
        while started.elapsed() < self.time_limit {
            self.write(&format_request(self.sequence, command))?;
            let mut data = Vec::new();
            if let Some(result) = self.reply(&mut data, &mut damaged)? {
                return result.map(|()| data);
            }
            // The rest of this reply may still come, and must not be taken for the reply to the next request. Only
            // commands that change nothing give data, so one can be carried out again under a new number
            if !data.is_empty() {
                self.sequence += 1;
                damaged = false;
            }
            // Sent twice, it could restart the coaster twice
            if command == "reset" {
                break;
            }
            self.repeats += 1;
        }
        Err(Failure::TimedOut)
    }

    /// Sends text as it is. For requests that are not as they should be.
    pub fn write(&mut self, text: &str) -> Result<(), Failure> {
        match self.port.write_all(text.as_bytes()) {
            // The coaster is still busy, and has no room for it. `send` tries again
            Err(e) if e.kind() == ErrorKind::TimedOut => Ok(()),
            sent => sent.map_err(|_| Failure::Closed),
        }
    }

    /// Reads until the final line of the reply, and adds its data lines to `data`. Gives nothing if the final line does
    /// not come in time, or if a line was damaged. `damaged` stays true until the final line, which can come after the
    /// request is sent again.
    fn reply(
        &mut self,
        data: &mut Vec<String>,
        damaged: &mut bool,
    ) -> Result<Option<Result<(), Failure>>, Failure> {
        let mut last_received = Instant::now();
        while last_received.elapsed() < self.send_again {
            let Some(line) = self.line()? else { continue };
            last_received = Instant::now();
            match parse_reply(&line) {
                None => *damaged = true,
                // The rest of an earlier reply, to a request that was sent twice
                Some((sequence, _)) if sequence != self.sequence => {}
                Some((_, Reply::Data(line))) => data.push(line.into()),
                Some(_) if *damaged => {
                    *damaged = false;
                    return Ok(None);
                }
                Some((_, Reply::Done)) => return Ok(Some(Ok(()))),
                Some((_, Reply::Failed(reason))) => {
                    return Ok(Some(Err(Failure::Refused(reason.into()))));
                }
            }
        }
        Ok(None)
    }

    /// The next line from the coaster, or nothing if it takes longer than 0.1 s.
    pub fn line(&mut self) -> Result<Option<String>, Failure> {
        if let Some(end) = self.received.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.received.drain(..=end).collect();
            return Ok(Some(String::from_utf8_lossy(&line).into()));
        }
        let mut buffer = [0; 1024];
        match self.port.read(&mut buffer) {
            Ok(length) if length > 0 => self.received.extend(&buffer[..length]),
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
            _ => return Err(Failure::Closed),
        }
        Ok(None)
    }
}

/// A simulated coaster. It is turned off when this is dropped.
pub struct Coaster {
    process: Child,
    folder: PathBuf,
    pub commands: Commands,
    /// How fast `turn` turns the encoder, in steps per second.
    pub turn_speed: u32,
}

impl Coaster {
    /// Turns on a new coaster. `folder` is emptied, and keeps its files.
    pub fn start(program: &str, folder: &Path) -> Self {
        Self::start_with_flash(program, folder, &[])
    }

    /// Like `start`, with these bytes at the start of its flash.
    pub fn start_with_flash(program: &str, folder: &Path, flash: &[u8]) -> Self {
        let _ = fs::remove_dir_all(folder);
        fs::create_dir_all(folder).unwrap();
        fs::write(folder.join("flash"), flash).unwrap();
        let process = Command::new(program)
            .arg(folder)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(File::create(folder.join("log")).unwrap())
            .spawn()
            .unwrap();
        let commands = connect(folder);
        Self {
            process,
            folder: folder.into(),
            commands,
            turn_speed: 10,
        }
    }

    /// What the coaster logged: warnings, errors and any panic.
    pub fn log(&self) -> String {
        fs::read_to_string(self.folder.join("log")).unwrap()
    }

    /// Sends a command that may be refused.
    #[track_caller]
    pub fn try_send(&mut self, command: &str) -> Result<Vec<String>, String> {
        match self.commands.send(command) {
            Ok(data) => Ok(data),
            Err(Failure::Refused(reason)) => Err(reason),
            Err(failure) => panic!("{failure:?} during `{command}`. Log:\n{}", self.log()),
        }
    }

    #[track_caller]
    pub fn send(&mut self, command: &str) -> Vec<String> {
        let result = self.try_send(command);
        result.unwrap_or_else(|reason| panic!("`{command}` was refused: {reason}"))
    }

    /// The `name=value` pairs of a reply.
    #[track_caller]
    pub fn values(&mut self, command: &str) -> HashMap<String, String> {
        let lines = self.send(command);
        let pairs = lines.iter().flat_map(|line| line.split(' '));
        let pairs = pairs.filter_map(|pair| pair.split_once('='));
        pairs.map(|(k, v)| (k.into(), v.into())).collect()
    }

    /// One value from a reply.
    #[track_caller]
    pub fn value(&mut self, command: &str, name: &str) -> String {
        let value = self.values(command).remove(name);
        value.unwrap_or_else(|| panic!("`{command}` gave no {name}"))
    }

    /// The reply to a command that gives one line.
    #[track_caller]
    pub fn get(&mut self, command: &str) -> String {
        let mut lines = self.send(command);
        assert_eq!(lines.len(), 1, "`{command}` gave {lines:?}");
        lines.remove(0)
    }

    /// The name of the application's state.
    #[track_caller]
    pub fn state(&mut self) -> String {
        self.value("status", "state")
    }

    /// Presses the button, and gives the coaster time to act on it.
    #[track_caller]
    pub fn click(&mut self) {
        self.send("btn click");
        self.advance(0.3);
    }

    /// Turns the encoder. Negative is anticlockwise.
    #[track_caller]
    pub fn turn(&mut self, steps: i32) {
        let speed = self.turn_speed;
        self.send(&format!("enc {steps} {speed}"));
    }

    /// Lets this many seconds pass.
    #[track_caller]
    pub fn advance(&mut self, seconds: f64) {
        self.send(&format!("sim advance {seconds}"));
    }

    /// 1 for each lit pixel of the screen, from left to right, then down.
    #[track_caller]
    pub fn screen(&mut self) -> Vec<u8> {
        screen_from_dump(&self.send("display dump"))
    }

    /// Whether the application has asked the bootloader for update mode. The simulated coaster has no bootloader, so the
    /// application starts again, as after turning the power off and on.
    pub fn update_mode_was_started(&self) -> bool {
        self.folder.join("update-mode").exists()
    }

    /// Turns the coaster off and on. Only what is in its flash and its clock is kept.
    pub fn restart(&mut self) {
        match self.commands.send("reset") {
            Ok(_) | Err(Failure::Closed) => {}
            Err(failure) => panic!("{failure:?} during reset"),
        }
        // The old connection closes when the coaster stops
        let started = Instant::now();
        while self.commands.line() != Err(Failure::Closed) {
            assert!(started.elapsed() < TIME_LIMIT, "the coaster did not stop");
        }
        self.commands = connect(&self.folder);
    }
}

/// 1 for each lit pixel, from the reply to `display dump`.
#[track_caller]
pub fn screen_from_dump(lines: &[String]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (number, line) in lines.iter().enumerate() {
        let data = line.strip_prefix(&format!("{number:02} ")).unwrap();
        let digits = data.as_bytes().chunks(2);
        let digits = digits.map(|byte| std::str::from_utf8(byte).unwrap());
        bytes.extend(digits.map(|byte| u8::from_str_radix(byte, 16).unwrap()));
    }
    screen_from_memory(&bytes)
}

/// 1 for each lit pixel, from the bytes that the display was sent.
#[track_caller]
pub fn screen_from_memory(bytes: &[u8]) -> Vec<u8> {
    assert_eq!(bytes.len(), WIDTH * HEIGHT / 8);
    // Each byte is 8 pixels of one column, with the top one in the lowest bit
    (0..WIDTH * HEIGHT)
        .map(|i| (i % WIDTH, i / WIDTH))
        .map(|(x, y)| bytes[y / 8 * WIDTH + x] >> (y % 8) & 1)
        .collect()
}

fn connect(folder: &Path) -> Commands {
    let started = Instant::now();
    loop {
        if let Ok(mut commands) = Commands::open(&folder.join("port"))
            && commands.send("version").is_ok()
        {
            return commands;
        }
        if started.elapsed() > TIME_LIMIT {
            let log = fs::read_to_string(folder.join("log")).unwrap_or_default();
            panic!("the coaster did not start. Log:\n{log}");
        }
        thread::sleep(Duration::from_millis(5));
    }
}

impl Drop for Coaster {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}
