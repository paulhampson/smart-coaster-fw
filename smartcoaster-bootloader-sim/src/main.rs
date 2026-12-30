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

//! A simulated coaster in update mode, connected through standard input and output.
//!
//! `smartcoaster-bootloader-sim [--wrong-hash] <running firmware> <result file>`
//!
//! When the transfer ends or the connection closes, the coaster is turned off and on. The firmware that then runs, and
//! the erased flash after it, are written to the result file.

use smartcoaster_bootloader_sim::{Coaster, WrongHash};
use std::io::{stdin, stdout};

fn main() -> std::io::Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let wrong_hash = args.first().is_some_and(|arg| arg == "--wrong-hash");
    if wrong_hash {
        args.remove(0);
    }
    let [running, result] = &args[..] else {
        panic!("expected the running firmware and the result file");
    };

    let coaster = Coaster::running(&std::fs::read(running)?);
    if wrong_hash {
        coaster.download(WrongHash::new(stdin()), stdout());
    } else {
        coaster.download(stdin(), stdout());
    }
    std::fs::write(result, coaster.start())
}
