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

//! Log reading never stops without a fault, and starts again with the next test.

use smartcoaster_on_target::log_memory::Event;
use smartcoaster_on_target::log_reader::{Found, LogReader};

fn reads(reader: &mut LogReader, text: &str) {
    reader.poll(|found| {
        found.push(Found::Log(1, Event::Bytes(text.into())));
        Ok(None)
    });
}

fn log(text: &str) -> Found {
    Found::Log(1, Event::Bytes(text.into()))
}

fn fault(text: &str) -> Found {
    Found::Fault(text.into())
}

#[test]
fn a_panic_while_reading_is_a_fault_and_the_next_start_reads_again() {
    let mut reader = LogReader::default();
    reader.start();
    reads(&mut reader, "one");
    reader.poll(|_| panic!("no such register"));
    reads(&mut reader, "two");
    let line = "the log could not be read, because the program panicked: no such register";
    assert_eq!(reader.take(), [log("one"), fault(line)]);

    reader.start();
    reads(&mut reader, "three");
    assert_eq!(reader.take(), [log("three")]);
}

#[test]
fn a_failure_of_the_probe_or_the_firmware_is_reported_once() {
    let mut reader = LogReader::default();
    reader.start();
    reader.poll(|_| Err("unplugged".into()));
    reader.poll(|_| Err("unplugged".into()));
    let line = "the debug probe could not read the log: unplugged";
    assert_eq!(reader.take(), [fault(line)]);

    reader.start();
    reader.poll(|found| {
        found.push(log("last words"));
        Ok(Some("the processor stopped".into()))
    });
    reads(&mut reader, "more");
    let expected = [log("last words"), fault("the processor stopped")];
    assert_eq!(reader.take(), expected);
}

#[test]
fn nothing_is_read_before_a_start_or_after_a_stop() {
    let mut reader = LogReader::default();
    reads(&mut reader, "too early");
    assert_eq!(reader.take(), []);
    reader.start();
    reads(&mut reader, "from the last test");
    reader.stop();
    reads(&mut reader, "too late");
    reader.start();
    assert_eq!(reader.take(), []);
}

#[test]
fn only_one_expected_restart_is_left_out() {
    let restart = |reader: &mut LogReader| {
        reader.poll(|found| {
            found.push(Found::Log(1, Event::Restarted));
            Ok(None)
        });
    };
    let mut reader = LogReader::default();
    reader.start();
    restart(&mut reader);
    assert_eq!(reader.take(), [Found::Log(1, Event::Restarted)]);

    reader.expect_restart();
    reads(&mut reader, "before");
    restart(&mut reader);
    reads(&mut reader, "after");
    assert_eq!(reader.take(), [log("before"), log("after")]);
    restart(&mut reader);
    assert_eq!(reader.take(), [Found::Log(1, Event::Restarted)]);

    // One that did not come is not expected after the next start
    reader.expect_restart();
    reader.start();
    restart(&mut reader);
    assert_eq!(reader.take(), [Found::Log(1, Event::Restarted)]);
}
