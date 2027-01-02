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

//! The host's end of the test command interface, with a connection that holds up or damages replies.

use serialport::{SerialPort, TTYPort};
use smartcoaster_sim::{Commands, Failure};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

/// Longer than the host waits before it sends a request again.
const GAP: Duration = Duration::from_millis(1500);

/// CRC-16/IBM-3740.
fn checksum(text: &str) -> u16 {
    text.bytes().fold(0xFFFF, |checksum, byte| {
        (0..8).fold(checksum ^ (u16::from(byte) << 8), |c, _| {
            c << 1 ^ if c & 0x8000 != 0 { 0x1021 } else { 0 }
        })
    })
}

/// A coaster that answers each request with these data lines. `write_first` writes the first reply.
fn answer(
    data: &'static [&str],
    write_first: impl Fn(&mut TTYPort, Vec<String>) + Send + 'static,
) -> Commands {
    let (mut coaster, host) = TTYPort::pair().unwrap();
    let commands = Commands::open(Path::new(&host.name().unwrap())).unwrap();
    coaster.set_timeout(Duration::from_secs(60)).unwrap();
    thread::spawn(move || {
        // Keeps the port open until the test ends
        let _host = host;
        let requests = BufReader::new(coaster.try_clone_native().unwrap());
        for (number, request) in requests.lines().map_while(Result::ok).enumerate() {
            let sequence = request.split(' ').next().unwrap();
            let data = data.iter().map(|line| format!("{sequence} : {line}"));
            let lines = data.chain([format!("{sequence} ok")]);
            let lines = lines.map(|line| format!("{line} *{:04X}\n", checksum(&line)));
            if number == 0 {
                write_first(&mut coaster, lines.collect());
            } else {
                coaster
                    .write_all(lines.collect::<String>().as_bytes())
                    .unwrap();
            }
        }
    });
    commands
}

#[test]
fn the_end_of_a_held_up_reply_is_not_taken_for_all_of_it() {
    let mut commands = answer(&["a", "b", "c", "d"], |port, lines| {
        port.write_all(lines[..2].concat().as_bytes()).unwrap();
        thread::sleep(GAP);
        port.write_all(lines[2..].concat().as_bytes()).unwrap();
    });
    let whole = Ok::<_, Failure>(["a", "b", "c", "d"].map(String::from).to_vec());
    assert_eq!(commands.send("log dump 4"), whole);
    // Nor for the reply to the next request
    assert_eq!(commands.send("log dump 4"), whole);
}

#[test]
fn a_damaged_line_before_a_gap_is_not_forgotten() {
    let mut commands = answer(&["a", "b", "c"], |port, lines| {
        port.write_all(lines[0].replace(": a", ": x").as_bytes())
            .unwrap();
        thread::sleep(GAP);
        port.write_all(lines[1..].concat().as_bytes()).unwrap();
    });
    let whole = Ok::<_, Failure>(["a", "b", "c"].map(String::from).to_vec());
    assert_eq!(commands.send("log dump 3"), whole);
}

#[test]
fn a_damaged_line_makes_the_host_ask_again() {
    let mut commands = answer(&["a", "b"], |port, lines| {
        let reply = lines.concat().replace(": b", ": x");
        port.write_all(reply.as_bytes()).unwrap();
    });
    let whole = Ok::<_, Failure>(["a", "b"].map(String::from).to_vec());
    assert_eq!(commands.send("log dump 2"), whole);
}

#[test]
fn a_port_that_takes_no_more_data_is_not_a_closed_connection() {
    // Nobody reads at the other end, as when the coaster is busy
    let (_coaster, host) = TTYPort::pair().unwrap();
    let mut commands = Commands::open(Path::new(&host.name().unwrap())).unwrap();
    commands.time_limit = Duration::from_secs(2);
    // One byte at a time, because a write of more blocks if only a part of it fits
    while {
        let begun = Instant::now();
        assert_eq!(commands.write("x"), Ok(()));
        begun.elapsed() < Duration::from_millis(90)
    } {}
    assert_eq!(commands.send("log count"), Err(Failure::TimedOut));
}

#[test]
fn the_host_counts_what_it_sent_again() {
    let mut commands = answer(&["a"], |_, _| {});
    let whole = Ok::<_, Failure>(vec!["a".into()]);
    assert_eq!(commands.send("log dump 1"), whole);
    assert_eq!(commands.repeats, 1);
    assert_eq!(commands.send("log dump 1"), whole);
    assert_eq!(commands.repeats, 1);
}
