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

//! The settings and drinks that a coaster has before an update, and whether they are there afterwards.

use embedded_storage_async::nor_flash::{
    ErrorType, NorFlash, NorFlashError, NorFlashErrorKind, ReadNorFlash,
};
use smartcoaster_core::storage::StoredDataValue;
use smartcoaster_core::storage::historical::{DATA_BUFFER_SIZE, LogEncodeDecode, SimpleLogEntry};
use smartcoaster_core::storage::layout;
use smartcoaster_core::storage::storage_manager::{
    StorageManager, StorageManagerSequentialStorage, StoredLogConfig,
};
use std::ops::Range;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

const SECTOR: u32 = 4096;
const ERASED: u8 = 0xFF;

/// Where firmware up to v2026.1.0 keeps its data, in the partition of the newer firmware: the log, then the settings
const OLD_DATA: Range<u32> = layout::FORMER_CONSUMPTION_LOG.start..layout::SETTINGS.end;
/// The start of the larger log of newer firmware. The drinks are moved to it, and fit in this
const NEW_LOG: Range<u32> =
    layout::CONSUMPTION_LOG.start..layout::CONSUMPTION_LOG.start + 2 * SECTOR;

/// The parts of flash to read for [`problem`], as addresses in flash and their sizes.
pub const PARTS: [(u32, usize); 2] = [part(NEW_LOG), part(OLD_DATA)];

// The layout counts from the start of flash
const FLASH: u32 = 0x1000_0000;

const fn part(range: Range<u32>) -> (u32, usize) {
    let start = FLASH + layout::PARTITION.start + range.start;
    (start, (range.end - range.start) as usize)
}

const DRINKS: u8 = 20;
/// The keys and values of settings, as `settings_store.rs` has them. The gradient is so small that an empty scale still
/// shows about 0 g
const SETTINGS: [(u16, StoredDataValue); 4] = [
    (1, StoredDataValue::Float(1e-7)),
    (2, StoredDataValue::SmallUInt(200)),
    (6, StoredDataValue::UInt(2750)),
    (9, StoredDataValue::UInt(180)),
];

/// The time and the data of a drink. Each is different.
fn drink(number: u8) -> Vec<u8> {
    let [year_low, year_high] = 2026u16.to_le_bytes();
    let mut record = vec![year_low, year_high, 12, 1 + number, 14, 30, number, 0, 0, 0];
    let mut add = |data| {
        let mut buffer = [0; DATA_BUFFER_SIZE];
        let length = SimpleLogEntry { data }.encode(&mut buffer);
        record.extend(&buffer[..length.expect("it fits")]);
    };
    // As in `DrinkMonitorLogData`
    add(StoredDataValue::Float(180.0));
    add(StoredDataValue::UInt(2750));
    add(StoredDataValue::SmallUInt(0));
    add(StoredDataValue::Float(100.0 + f32::from(number)));
    add(StoredDataValue::Time(Default::default()));
    add(StoredDataValue::Float(50.0 + f32::from(number)));
    record
}

/// A copy of the partition with the application's data.
pub struct Memory<'a>(pub &'a mut [u8]);

#[derive(Debug)]
pub struct Refused;

impl NorFlashError for Refused {
    fn kind(&self) -> NorFlashErrorKind {
        NorFlashErrorKind::Other
    }
}

impl ErrorType for Memory<'_> {
    type Error = Refused;
}

impl ReadNorFlash for Memory<'_> {
    const READ_SIZE: usize = 1;

    async fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), Refused> {
        let start = offset as usize;
        let source = self.0.get(start..start + bytes.len()).ok_or(Refused)?;
        bytes.copy_from_slice(source);
        Ok(())
    }

    fn capacity(&self) -> usize {
        self.0.len()
    }
}

impl NorFlash for Memory<'_> {
    const WRITE_SIZE: usize = 1;
    const ERASE_SIZE: usize = SECTOR as usize;

    async fn erase(&mut self, from: u32, to: u32) -> Result<(), Refused> {
        let sectors = self.0.get_mut(from as usize..to as usize);
        sectors.ok_or(Refused)?.fill(ERASED);
        Ok(())
    }

    async fn write(&mut self, offset: u32, bytes: &[u8]) -> Result<(), Refused> {
        let start = offset as usize;
        let target = self.0.get_mut(start..start + bytes.len()).ok_or(Refused)?;
        // As in real flash, a write can only clear bits
        target.iter_mut().zip(bytes).for_each(|(t, b)| *t &= b);
        Ok(())
    }
}

/// Flash in memory never waits, so what is not ready has only let others go first.
pub fn run<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    loop {
        if let Poll::Ready(output) = future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            return output;
        }
    }
}

fn blank() -> Vec<u8> {
    vec![ERASED; layout::PARTITION.len()]
}

fn bytes(range: Range<u32>) -> Range<usize> {
    range.start as usize..range.end as usize
}

pub fn log(storage_range: Range<u32>) -> StoredLogConfig {
    StoredLogConfig {
        storage_range,
        allow_overwrite_old: true,
    }
}

pub async fn open(partition: &mut [u8]) -> StorageManagerSequentialStorage<Memory<'_>> {
    let mut storage = StorageManagerSequentialStorage::new();
    storage
        .initialise(Memory(partition), layout::SETTINGS)
        .await;
    storage
}

/// What a coaster with release v2026.1.0 has stored: its address in flash, and the bytes.
pub fn before_the_update() -> (u32, Vec<u8>) {
    let mut partition = blank();
    run(async {
        let mut storage = open(&mut partition).await;
        for (key, value) in SETTINGS {
            let saved = storage.save_key_value_pair(key, value).await;
            saved.expect("there is room for the settings");
        }
        for number in 0..DRINKS {
            let log = log(layout::FORMER_CONSUMPTION_LOG);
            let written = storage.write_log_data(&log, &drink(number)).await;
            written.expect("there is room for the drinks");
        }
    });
    let (address, _) = part(OLD_DATA);
    (address, partition[bytes(OLD_DATA)].to_vec())
}

/// What is missing after the update. `parts` are the contents of [`PARTS`].
pub fn problem(parts: &[Vec<u8>]) -> Option<String> {
    let mut partition = blank();
    for (range, part) in [NEW_LOG, OLD_DATA].into_iter().zip(parts) {
        partition[bytes(range)].copy_from_slice(part);
    }
    run(async {
        let mut storage = open(&mut partition).await;
        for (key, expected) in SETTINGS {
            let value = storage.read_key_value_pair::<StoredDataValue>(key).await;
            if !matches!(value, Ok(Some(value)) if value == expected) {
                return Some(format!("setting {key} is {value:?}, not {expected:?}"));
            }
        }
        let mut records = vec![[0; DATA_BUFFER_SIZE]; usize::from(DRINKS) + 1];
        let log = log(layout::CONSUMPTION_LOG);
        let count = storage.get_log_items(&log, 0, records.len(), &mut records);
        let count = count.await.unwrap_or(0);
        for number in 0..DRINKS {
            let (expected, index) = (drink(number), usize::from(number));
            if index >= count || records[index][..expected.len()] != expected {
                return Some(format!(
                    "drink {} of {DRINKS} is not in the history",
                    number + 1
                ));
            }
        }
        None
    })
}
