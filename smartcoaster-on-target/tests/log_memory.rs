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

//! The log is read from memory without losing anything, and without a write that could do harm.

use smartcoaster_on_target::log_memory::{Event, LogBuffer, Memory, has_written_log};
use std::collections::BTreeMap;

const BLOCK: u32 = 0x2000_00D8;
const BUFFER: u32 = 0x2000_1000;
const SIZE: u32 = 16;
/// Where the words of the block are
const BUFFER_ADDRESS: u32 = BLOCK + 28;
const WRITE: u32 = BLOCK + 36;
const READ: u32 = BLOCK + 40;
const FLAGS: u32 = BLOCK + 44;
const TRIM: u32 = 1;
const WAIT_IF_FULL: u32 = 2;

/// The coaster's RAM, with the firmware's end of the log.
#[derive(Default)]
struct Ram {
    words: BTreeMap<u32, u32>,
    written: Vec<u32>,
}

impl Memory for Ram {
    fn read(&mut self, address: u32, words: &mut [u32]) -> Result<(), String> {
        for (address, word) in (address..).step_by(4).zip(words) {
            *word = self.words.get(&address).copied().unwrap_or(0);
        }
        Ok(())
    }

    fn write(&mut self, address: u32, word: u32) -> Result<(), String> {
        self.written.push(address);
        self.words.insert(address, word);
        Ok(())
    }
}

impl Ram {
    /// What the firmware does when it starts.
    fn start(&mut self) {
        let id = b"SEGGER RTT\0\0\0\0\0\0".chunks(4);
        let id = id.map(|word| u32::from_le_bytes(word.try_into().unwrap()));
        let rest = [1, 0, 0x2000_0100, BUFFER, SIZE, 0, 0, TRIM];
        for (address, word) in (BLOCK..).step_by(4).zip(id.chain(rest)) {
            self.words.insert(address, word);
        }
    }

    /// What the firmware does when it logs.
    fn log(&mut self, text: &str) {
        for byte in text.bytes() {
            let at = self.words[&WRITE];
            let word = self.words.entry(BUFFER + at / 4 * 4).or_default();
            let shift = at % 4 * 8;
            *word = *word & !(0xFF << shift) | u32::from(byte) << shift;
            self.words.insert(WRITE, (at + 1) % SIZE);
        }
    }
}

fn bytes(text: &str) -> Option<Event> {
    Some(Event::Bytes(text.into()))
}

#[test]
fn nothing_is_read_before_the_firmware_has_started() {
    let mut ram = Ram::default();
    let mut log = LogBuffer::new(BLOCK);
    assert_eq!(log.poll(&mut ram).unwrap(), None);
    assert_eq!(ram.written, [0; 0]);
    ram.start();
    ram.log("start");
    assert_eq!(log.poll(&mut ram).unwrap(), bytes("start"));
}

#[test]
fn all_bytes_are_read_once_also_round_the_end_of_the_buffer() {
    let mut ram = Ram::default();
    ram.start();
    let mut log = LogBuffer::new(BLOCK);
    assert_eq!(log.poll(&mut ram).unwrap(), None);
    assert_eq!(ram.words[&FLAGS], WAIT_IF_FULL, "it must not drop messages");
    for text in ["0123456789", "abcdefghijklmno", "xyz"] {
        ram.log(text);
        assert_eq!(log.poll(&mut ram).unwrap(), bytes(text));
        assert_eq!(ram.words[&READ], ram.words[&WRITE]);
        assert_eq!(log.poll(&mut ram).unwrap(), None);
    }
}

#[test]
fn a_restart_is_noticed_and_the_new_log_is_read() {
    let mut ram = Ram::default();
    ram.start();
    ram.log("one");
    let mut log = LogBuffer::new(BLOCK);
    log.poll(&mut ram).unwrap();

    ram.start();
    ram.log("two");
    assert_eq!(log.poll(&mut ram).unwrap(), Some(Event::Restarted));
    assert_eq!(log.poll(&mut ram).unwrap(), bytes("two"));

    // The bootloader has written over the block
    ram.words.insert(BLOCK, 0);
    assert_eq!(log.poll(&mut ram).unwrap(), Some(Event::Restarted));
    assert_eq!(log.poll(&mut ram).unwrap(), None);
}

#[test]
fn a_restart_that_was_asked_for_is_not_reported() {
    let mut ram = Ram::default();
    ram.start();
    let mut log = LogBuffer::new(BLOCK);
    log.poll(&mut ram).unwrap();
    log.forget();
    ram.start();
    ram.log("two");
    assert_eq!(log.poll(&mut ram).unwrap(), bytes("two"));
}

#[test]
fn nothing_is_written_to_the_log_of_the_bootloader() {
    let mut ram = Ram::default();
    ram.start();
    ram.log("boot");
    let mut log = LogBuffer::read_only(BLOCK);
    assert_eq!(log.poll(&mut ram).unwrap(), bytes("boot"));
    ram.log("loader");
    assert_eq!(log.poll(&mut ram).unwrap(), bytes("loader"));
    // The application has started, and uses this memory
    ram.words.insert(BLOCK, 0x1234);
    assert_eq!(log.poll(&mut ram).unwrap(), None);
    assert_eq!(ram.written, [0; 0]);
}

#[test]
fn a_full_log_of_the_bootloader_is_reported_once() {
    let mut ram = Ram::default();
    ram.start();
    let mut log = LogBuffer::read_only(BLOCK);
    ram.log("0123456789abcde");
    assert_eq!(log.poll(&mut ram).unwrap(), bytes("0123456789abcde"));
    assert_eq!(log.poll(&mut ram).unwrap(), Some(Event::Lost));
    assert_eq!(log.poll(&mut ram).unwrap(), None);
}

#[test]
fn a_block_that_makes_no_sense_is_not_used() {
    for (address, word) in [(WRITE, SIZE), (READ, SIZE), (BUFFER_ADDRESS, 0x1000_0000)] {
        let mut ram = Ram::default();
        ram.start();
        ram.words.insert(address, word);
        assert_eq!(LogBuffer::new(BLOCK).poll(&mut ram).unwrap(), None);
        assert_eq!(ram.written, [0; 0]);
    }
}

#[test]
fn a_log_with_something_in_it_shows_that_the_firmware_runs() {
    let mut ram = Ram::default();
    assert_eq!(has_written_log(&mut ram, BLOCK), Ok(false));
    ram.start();
    assert_eq!(has_written_log(&mut ram, BLOCK), Ok(false));
    ram.words.insert(WRITE, 5);
    assert_eq!(has_written_log(&mut ram, BLOCK), Ok(true));
    assert_eq!(ram.written, [0; 0]);
}

#[test]
fn the_log_of_the_bootloader_is_emptied_only_while_that_is_asked_for() {
    let mut ram = Ram::default();
    ram.start();
    let mut log = LogBuffer::read_only(BLOCK);
    log.empty(true);
    for part in ["0123456789", "abcdefghij", "ABCDEFGHIJ"] {
        ram.log(part);
        assert_eq!(log.poll(&mut ram), Ok(bytes(part)));
    }
    assert!(ram.written.iter().all(|address| *address == READ));
    assert_eq!(ram.written.len(), 3);

    log.empty(false);
    ram.log("xyz");
    assert_eq!(log.poll(&mut ram), Ok(bytes("xyz")));
    assert_eq!(ram.written.len(), 3);
}
