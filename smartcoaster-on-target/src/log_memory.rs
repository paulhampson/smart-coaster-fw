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

//! Reads the firmware's log from the coaster's memory while the firmware runs.
//!
//! `defmt-rtt` keeps a small block with a fixed text, and a buffer that it fills and the computer empties. The debug probe
//! reads both.

use std::ops::Range;

/// The coaster's memory, as the debug probe sees it. Addresses are multiples of 4.
pub trait Memory {
    fn read(&mut self, address: u32, words: &mut [u32]) -> Result<(), String>;
    fn write(&mut self, address: u32, word: u32) -> Result<(), String>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Bytes(Vec<u8>),
    /// The firmware has started again
    Restarted,
    /// The buffer is full, so the firmware drops what it logs
    Lost,
}

const ID: [u8; 16] = *b"SEGGER RTT\0\0\0\0\0\0";
pub const ID_WORDS: usize = ID.len() / 4;
const BLOCK_WORDS: usize = 12;
const READ_POSITION: u32 = 40;
const FLAGS: u32 = 44;
const MODE_MASK: u32 = 3;
/// The firmware waits when the buffer is full. It sets another mode each time that it starts
const WAIT_IF_FULL: u32 = 2;
const RAM: Range<u32> = 0x2000_0000..0x2004_2000;

struct Block {
    buffer: u32,
    size: u32,
    write: u32,
    read: u32,
    flags: u32,
}

impl Block {
    /// Gives nothing if there is no block, or if it makes no sense.
    fn read(memory: &mut impl Memory, address: u32) -> Result<Option<Self>, String> {
        let mut words = [0; BLOCK_WORDS];
        memory.read(address, &mut words)?;
        let id = words[..ID_WORDS].iter().flat_map(|word| word.to_le_bytes());
        let [.., buffer, size, write, read, flags] = words;
        let end = buffer.checked_add(size);
        let is_block = id.eq(ID)
            && RAM.contains(&buffer)
            && end.is_some_and(|end| end <= RAM.end)
            && write < size
            && read < size;
        Ok(is_block.then_some(Self {
            buffer,
            size,
            write,
            read,
            flags,
        }))
    }
}

/// Whether there is a log at this address, with something in it. Any version of the firmware writes some at each start.
pub fn has_written_log(memory: &mut impl Memory, address: u32) -> Result<bool, String> {
    let block = Block::read(memory, address)?;
    Ok(block.is_some_and(|block| block.write != block.read))
}

/// The log of one image. The bootloader and the application each have their own.
pub struct LogBuffer {
    address: u32,
    read_only: bool,
    /// Although it is `read_only`
    is_emptied: bool,
    /// Where to read next, once the log was found
    position: Option<u32>,
    reported_full: bool,
}

impl LogBuffer {
    /// The firmware waits when the buffer is full, so nothing is lost.
    pub fn new(address: u32) -> Self {
        Self {
            address,
            read_only: false,
            is_emptied: false,
            position: None,
            reported_full: false,
        }
    }

    /// Does not write, except after [`Self::empty`]. For the bootloader, because the application uses the same memory a moment later.
    pub fn read_only(address: u32) -> Self {
        Self {
            read_only: true,
            ..Self::new(address)
        }
    }

    /// Whether a log that is otherwise only read is emptied too, for while the bootloader logs more than there is room for.
    /// It must end before the application starts.
    pub fn empty(&mut self, is_emptied: bool) {
        self.is_emptied = is_emptied;
    }

    /// Before a restart that is asked for, so that it is not reported.
    pub fn forget(&mut self) {
        self.position = None;
        self.reported_full = false;
    }

    /// What has happened since the last call.
    pub fn poll(&mut self, memory: &mut impl Memory) -> Result<Option<Event>, String> {
        let block = Block::read(memory, self.address)?;
        let Some(block) = block else {
            let was_open = self.position.is_some();
            self.forget();
            // The bootloader's block goes away whenever the application starts
            return Ok((was_open && !self.read_only).then_some(Event::Restarted));
        };
        let position = match self.position {
            Some(_) if !self.read_only && block.flags & MODE_MASK != WAIT_IF_FULL => {
                self.forget();
                return Ok(Some(Event::Restarted));
            }
            Some(position) => position,
            None => {
                if !self.read_only {
                    let flags = block.flags & !MODE_MASK | WAIT_IF_FULL;
                    memory.write(self.address + FLAGS, flags)?;
                }
                self.position = Some(block.read);
                block.read
            }
        };

        if position == block.write {
            // Nothing empties the buffer of the bootloader, so once it is full it stays so
            let is_full = (block.write + 1) % block.size == block.read;
            if self.read_only && is_full && !self.reported_full {
                self.reported_full = true;
                return Ok(Some(Event::Lost));
            }
            return Ok(None);
        }
        let bytes = if position < block.write {
            read_bytes(memory, &block, position..block.write)?
        } else {
            let mut bytes = read_bytes(memory, &block, position..block.size)?;
            bytes.extend(read_bytes(memory, &block, 0..block.write)?);
            bytes
        };
        // If the firmware started again in the meantime, these bytes may be anything
        let after = Block::read(memory, self.address)?;
        let is_same = |after: Block| self.read_only || after.flags & MODE_MASK == WAIT_IF_FULL;
        if !after.is_some_and(is_same) {
            self.forget();
            return Ok((!self.read_only).then_some(Event::Restarted));
        }
        if !self.read_only || self.is_emptied {
            memory.write(self.address + READ_POSITION, block.write)?;
        }
        self.position = Some(block.write);
        Ok(Some(Event::Bytes(bytes)))
    }
}

fn read_bytes(
    memory: &mut impl Memory,
    block: &Block,
    positions: Range<u32>,
) -> Result<Vec<u8>, String> {
    let (start, end) = (block.buffer + positions.start, block.buffer + positions.end);
    let first_word = start / 4 * 4;
    let mut words = vec![0; (end - first_word).div_ceil(4) as usize];
    memory.read(first_word, &mut words)?;
    let bytes = words.iter().flat_map(|word| word.to_le_bytes());
    let bytes = bytes.skip((start - first_word) as usize);
    Ok(bytes.take(positions.len()).collect())
}
