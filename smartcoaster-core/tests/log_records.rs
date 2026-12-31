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

//! UT-LOG: the bytes of log records. Coasters in use hold history in this format, so it must not change. NVM-02.
//!
//! The format has been the same since release v0.3.0.

use chrono::{NaiveDate, NaiveTime};
use proptest::prelude::*;
use smartcoaster_core::drink_monitor::log_data::DrinkMonitorLogData;
use smartcoaster_core::hmi::screens::settings_menu::monitoring_options::MonitoringTargetPeriodOptions;
use smartcoaster_core::storage::StoredDataValue;
use smartcoaster_core::storage::historical::{
    DATA_BUFFER_SIZE, LogEncodeDecode, LogEncodeDecodeError, RetrievedLogEntry, SimpleLogEntry,
};
use smartcoaster_core::storage::settings::StorageError;
use smartcoaster_test_macros::req;
use std::panic::catch_unwind;

/// Where the type of each value is in a drink record
const TYPE_BYTES: [usize; 6] = [0, 5, 10, 12, 17, 25];

/// The target mode has 1 byte of data, so its type must not be that of a number, which has 4
const TARGET_MODE: usize = 10;
/// Where the total and the last drink are
const TOTAL: usize = 12;
const DRINK: usize = 25;
const NUMBER_TYPES: [u8; 2] = [1, 3];

const RECORD: [u8; 30] = [
    1, 0x00, 0x00, 0xFA, 0x42, // hourly target, 125.0
    3, 0xD0, 0x07, 0x00, 0x00, // daily target, 2000
    2, 1, // hourly mode
    1, 0x00, 0x80, 0xBB, 0x43, // total, 375.0
    4, 18, 30, 0, 0, 0, 0, 0, // target time, 18:30
    1, 0x00, 0x00, 0x16, 0x43, // this drink, 150.0
];

fn record() -> DrinkMonitorLogData {
    DrinkMonitorLogData::new(
        125.0,
        2000,
        MonitoringTargetPeriodOptions::Hourly,
        375.0,
        NaiveTime::from_hms_opt(18, 30, 0).unwrap(),
        150.0,
    )
}

#[test]
#[req("NVM-02")]
fn drink_record_has_fixed_bytes() {
    let mut buffer = [0; DATA_BUFFER_SIZE];
    assert_eq!(record().encode(&mut buffer).unwrap(), RECORD.len());
    assert_eq!(buffer[..RECORD.len()], RECORD);
}

#[test]
#[req("NVM-02")]
fn stored_drink_record_is_read_back() {
    let decoded = DrinkMonitorLogData::from_bytes(&RECORD).unwrap();
    assert_eq!(decoded.get_last_consumption(), 150.0);

    // Every field survives, not only the one with a getter
    let mut buffer = [0; RECORD.len()];
    decoded.encode(&mut buffer).unwrap();
    assert_eq!(buffer, RECORD);
}

#[test]
#[req("NVM-02")]
fn short_or_corrupt_drink_record_is_an_error() {
    for length in 0..RECORD.len() {
        assert!(matches!(
            DrinkMonitorLogData::from_bytes(&RECORD[..length]),
            Err(LogEncodeDecodeError::BufferTooSmall)
        ));
    }
    for type_byte in TYPE_BYTES {
        let mut corrupt = RECORD;
        corrupt[type_byte] = 0xFF;
        assert!(
            matches!(
                DrinkMonitorLogData::from_bytes(&corrupt),
                Err(LogEncodeDecodeError::DecodeFailed)
            ),
            "byte {type_byte}"
        );
    }
}

#[test]
#[req("NVM-02")]
fn no_room_for_drink_record_is_an_error() {
    let mut buffer = [0; RECORD.len() - 1];
    assert!(matches!(
        record().encode(&mut buffer),
        Err(LogEncodeDecodeError::BufferTooSmall)
    ));
}

#[test]
#[req("NVM-02")]
fn simple_record_is_read_back() {
    let mut buffer = [0; DATA_BUFFER_SIZE];
    let entry = SimpleLogEntry {
        data: StoredDataValue::UInt(77),
    };
    assert_eq!(entry.encode(&mut buffer).unwrap(), 5);
    assert_eq!(
        SimpleLogEntry::from_bytes(&buffer).unwrap().data,
        StoredDataValue::UInt(77)
    );
    assert!(matches!(
        SimpleLogEntry::from_bytes(&[99, 0]),
        Err(LogEncodeDecodeError::DecodeFailed)
    ));
}

#[test]
#[req("NVM-02")]
fn retrieved_entry_splits_time_and_data() {
    let mut buffer = [0; DATA_BUFFER_SIZE];
    buffer[..10].copy_from_slice(&[0xEA, 0x07, 12, 29, 23, 58, 1, 0xEF, 0xCD, 0xAB]);
    buffer[10..10 + RECORD.len()].copy_from_slice(&RECORD);

    let entry = RetrievedLogEntry::from_buffer(&buffer).unwrap();
    let expected = NaiveDate::from_ymd_opt(2026, 12, 29)
        .unwrap()
        .and_hms_nano_opt(23, 58, 1, 0x00ABCDEF)
        .unwrap();
    assert_eq!(entry.timestamp, expected);
    assert_eq!(entry.data[..RECORD.len()], RECORD);

    for (index, bad) in [(2, 13), (3, 32), (4, 24), (5, 60), (6, 60)] {
        let mut corrupt = buffer;
        corrupt[index] = bad;
        assert!(
            matches!(
                RetrievedLogEntry::from_buffer(&corrupt),
                Err(StorageError::DecodeError)
            ),
            "byte {index}"
        );
    }
}

/// Decodes without a panic, whatever the result
fn decodes(bytes: &[u8]) -> bool {
    catch_unwind(|| {
        DrinkMonitorLogData::from_bytes(bytes).map(|record| record.get_last_consumption())
    })
    .is_ok()
}

#[test]
#[req("NVM-02")]
fn damaged_type_never_panics() {
    for index in TYPE_BYTES {
        for value in 0..=u8::MAX {
            let mut damaged = RECORD;
            damaged[index] = value;
            assert!(decodes(&damaged), "byte {index} set to {value}");
        }
    }
}

fn assert_damaged(bytes: &[u8]) {
    let result = DrinkMonitorLogData::from_bytes(bytes);
    assert!(
        matches!(result, Err(LogEncodeDecodeError::DecodeFailed)),
        "{bytes:?}"
    );
}

#[test]
#[req("NVM-02")]
fn target_mode_damaged_into_a_number_is_an_error() {
    for value in NUMBER_TYPES {
        let mut damaged = RECORD;
        damaged[TARGET_MODE] = value;
        assert_damaged(&damaged);
    }
}

/// The day's total is worked out from these, so one damaged record would spoil it until midnight
#[test]
#[req("NVM-02", "MON-08")]
fn total_or_drink_that_is_not_a_number_is_an_error() {
    const UINT: u8 = 3;
    for index in [TOTAL, DRINK] {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut damaged = RECORD;
            damaged[index + 1..index + 5].copy_from_slice(&value.to_le_bytes());
            assert_damaged(&damaged);
        }
        let mut damaged = RECORD;
        damaged[index] = UINT;
        assert_damaged(&damaged);
    }
}

proptest! {
    #[test]
    #[req("NVM-02")]
    fn random_data_never_panics(
        mut data in prop::collection::vec(any::<u8>(), 0..DATA_BUFFER_SIZE),
        keep_types in any::<bool>(),
    ) {
        if keep_types {
            // Gets past the types, to the data
            for index in TYPE_BYTES {
                if let Some(byte) = data.get_mut(index) {
                    *byte = RECORD[index];
                }
            }
        }
        let _ = DrinkMonitorLogData::from_bytes(&data);
    }

    #[test]
    #[req("NVM-02")]
    fn random_entry_never_panics(bytes in prop::array::uniform32(any::<u8>())) {
        let mut buffer = [0; DATA_BUFFER_SIZE];
        buffer[..32].copy_from_slice(&bytes);
        if let Ok(entry) = RetrievedLogEntry::from_buffer(&buffer) {
            prop_assert_eq!(&entry.data[..22], &bytes[10..]);
        }
    }

    #[test]
    #[req("NVM-02")]
    fn any_drink_is_read_back(
        hourly in 0.0..1000.0f32,
        daily in 0..=10_000u32,
        total in 0.0..20_000.0f32,
        drink in 0.0..5000.0f32,
        minute in 0..24 * 60u32,
    ) {
        let time = NaiveTime::from_hms_opt(minute / 60, minute % 60, 0).unwrap();
        let mode = MonitoringTargetPeriodOptions::Daily;
        let record = DrinkMonitorLogData::new(hourly, daily, mode, total, time, drink);
        let mut buffer = [0; DATA_BUFFER_SIZE];
        let length = record.encode(&mut buffer).unwrap();

        let decoded = DrinkMonitorLogData::from_bytes(&buffer[..length]).unwrap();
        prop_assert_eq!(decoded.get_last_consumption(), drink);
        let mut again = [0; DATA_BUFFER_SIZE];
        decoded.encode(&mut again).unwrap();
        prop_assert_eq!(again, buffer);
    }
}
