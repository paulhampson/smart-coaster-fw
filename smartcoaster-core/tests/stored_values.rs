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

//! UT-SET: the bytes of stored values. Coasters in use hold data in this format, so it must not change. NVM-02.

use chrono::{NaiveDate, NaiveTime};
use sequential_storage::map::{SerializationError, Value};
use smartcoaster_core::storage::StoredDataValue;
use smartcoaster_test_macros::req;
use std::panic::catch_unwind;

fn examples() -> Vec<(StoredDataValue, Vec<u8>)> {
    let time = NaiveTime::from_hms_nano_opt(21, 45, 59, 0x01020304).unwrap();
    let date_time = NaiveDate::from_ymd_opt(2026, 12, 29)
        .unwrap()
        .and_hms_nano_opt(23, 58, 1, 0x00ABCDEF)
        .unwrap();
    vec![
        (StoredDataValue::Float(1.5), vec![1, 0x00, 0x00, 0xC0, 0x3F]),
        (StoredDataValue::SmallUInt(200), vec![2, 200]),
        (StoredDataValue::UInt(10_000), vec![3, 0x10, 0x27, 0, 0]),
        (
            StoredDataValue::Time(time),
            vec![4, 21, 45, 59, 0x04, 0x03, 0x02, 0x01],
        ),
        (
            StoredDataValue::DateTime(date_time),
            vec![5, 0xEA, 0x07, 12, 29, 23, 58, 1, 0xEF, 0xCD, 0xAB],
        ),
    ]
}

#[test]
#[req("NVM-02")]
fn values_have_fixed_bytes() {
    for (value, bytes) in examples() {
        let mut buffer = [0xAA; 16];
        let length = value.serialize_into(&mut buffer).unwrap();
        assert_eq!(&buffer[..length], bytes, "{value:?}");
        assert_eq!(value.get_serialization_buffer_size(), bytes.len());
        assert!(buffer[length..].iter().all(|b| *b == 0xAA), "{value:?}");
    }
}

#[test]
#[req("NVM-02")]
fn stored_bytes_are_read_back() {
    for (value, bytes) in examples() {
        assert_eq!(StoredDataValue::deserialize_from(&bytes), Ok(value));
    }
}

fn assert_cut_short_is_an_error(value: StoredDataValue, bytes: &[u8]) {
    assert_eq!(
        StoredDataValue::deserialize_from(bytes),
        Err(SerializationError::BufferTooSmall),
        "{value:?} cut to {} bytes",
        bytes.len()
    );
}

#[test]
#[req("NVM-02")]
fn short_data_is_an_error() {
    for (value, bytes) in examples() {
        // Numbers with some of their data are in the two tests below
        let is_number = matches!(value, StoredDataValue::Float(_) | StoredDataValue::UInt(_));
        let lengths = if is_number { 0..2 } else { 0..bytes.len() };
        for length in lengths {
            assert_cut_short_is_an_error(value, &bytes[..length]);
        }
    }
}

#[test]
#[should_panic(expected = "issue #33:")]
#[req("NVM-02")]
fn short_float_is_an_error() {
    let result = catch_unwind(|| {
        (2..5)
            .map(|length| StoredDataValue::deserialize_from(&[1, 0x00, 0x00, 0xC0, 0x3F][..length]))
            .collect::<Vec<_>>()
    });
    assert!(
        result.is_ok(),
        "issue #33: a cut-short number caused a panic"
    );
    assert_eq!(
        result.unwrap(),
        vec![Err(SerializationError::BufferTooSmall); 3]
    );
}

#[test]
#[should_panic(expected = "issue #33:")]
#[req("NVM-02")]
fn short_uint_is_an_error() {
    let result = catch_unwind(|| {
        (2..5)
            .map(|length| StoredDataValue::deserialize_from(&[3, 0x10, 0x27, 0, 0][..length]))
            .collect::<Vec<_>>()
    });
    assert!(
        result.is_ok(),
        "issue #33: a cut-short number caused a panic"
    );
    assert_eq!(
        result.unwrap(),
        vec![Err(SerializationError::BufferTooSmall); 3]
    );
}

#[test]
#[req("NVM-02")]
fn no_room_to_store_is_an_error() {
    for (value, bytes) in examples() {
        let mut buffer = vec![0; bytes.len() - 1];
        assert_eq!(
            value.serialize_into(&mut buffer),
            Err(SerializationError::BufferTooSmall),
            "{value:?}"
        );
    }
}

#[test]
#[req("NVM-02")]
fn invalid_data_is_an_error() {
    for bytes in [
        vec![6, 0, 0, 0, 0],                          // unknown type
        vec![4, 24, 0, 0, 0, 0, 0, 0],                // hour 24
        vec![5, 0xEA, 0x07, 13, 1, 0, 0, 0, 0, 0, 0], // month 13
        vec![5, 0xEA, 0x07, 2, 29, 0, 0, 0, 0, 0, 0], // 29 February 2026
        vec![5, 0xEA, 0x07, 1, 1, 0, 60, 0, 0, 0, 0], // minute 60
    ] {
        assert_eq!(
            StoredDataValue::deserialize_from(&bytes),
            Err(SerializationError::InvalidFormat),
            "{bytes:?}"
        );
    }
}
