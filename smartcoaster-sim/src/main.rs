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

//! A coaster that runs the real application, for tests.
//!
//! `smartcoaster-sim <folder>`
//!
//! `<folder>/port` is a link to its serial port, which takes the commands in section 4 of the verification plan. Its time
//! stands still except while it carries out a command. The folder also holds its flash and its clock while it restarts.

mod coaster;
mod hardware;
mod heap;
mod scheduler;

use coaster::Coaster;
use serialport::{SerialPort, TTYPort};
use smartcoaster_core::test_cli::Connection;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

struct Port(TTYPort);

impl Connection for Port {
    async fn send(&mut self, bytes: &[u8]) {
        // The host may have gone. It asks again when it is back
        let _ = self.0.write_all(bytes);
    }
}

struct Log;

impl log::Log for Log {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            eprintln!("{} {}: {}", record.level(), record.target(), record.args());
        }
    }

    fn flush(&self) {}
}

fn main() {
    let folder = std::env::args().nth(1).expect("expected a folder");
    let folder = Path::new(&folder);
    log::set_logger(&Log).unwrap();
    log::set_max_level(log::LevelFilter::Warn);

    let mut coaster = Coaster::start(folder);
    let (port, name) = TTYPort::pair().expect("no pseudo-terminal");
    let link = folder.join("port");
    let new_link = folder.join("port.new");
    let _ = std::fs::remove_file(&new_link);
    std::os::unix::fs::symlink(name.name().unwrap(), &new_link).unwrap();
    std::fs::rename(&new_link, &link).unwrap();

    let mut port = Port(port);
    let mut line = Vec::new();
    let mut buffer = [0; 256];
    while !coaster.resetting() {
        let length = match port.0.read(&mut buffer) {
            Ok(length) => length,
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted) => 0,
            Err(e) => panic!("{e}"),
        };
        for byte in &buffer[..length] {
            if *byte == b'\n' {
                if let Ok(request) = std::str::from_utf8(&line) {
                    coaster.handle(request, &mut port);
                }
                line.clear();
            } else {
                line.push(*byte);
            }
        }
    }

    std::fs::remove_file(&link).unwrap();
    coaster.save(folder);
    drop((port, name));
    let program = std::env::current_exe().unwrap();
    panic!("{}", Command::new(program).arg(folder).exec());
}
