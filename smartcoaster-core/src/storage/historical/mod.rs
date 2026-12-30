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

pub mod accessor;
pub mod manager;
pub mod messaging;

use crate::logging::{Debug2Format, error};
use crate::storage::StoredDataValue;
use crate::storage::settings::StorageError;
use chrono::NaiveDateTime;
use sequential_storage::map::{SerializationError, Value};

pub const DATA_BUFFER_SIZE: usize = 64;

#[derive(Debug)]
pub enum LogEncodeDecodeError {
    EncodeFailed,
    DecodeFailed,
    BufferTooSmall,
}

pub trait LogEncodeDecode {
    fn encode(&self, buf: &mut [u8]) -> Result<usize, LogEncodeDecodeError>;
    fn from_bytes(buf: &[u8]) -> Result<Self, LogEncodeDecodeError>
    where
        Self: Sized;
}

#[derive(Debug)]
pub struct SimpleLogEntry {
    pub data: StoredDataValue,
}

impl Default for SimpleLogEntry {
    fn default() -> Self {
        SimpleLogEntry {
            data: StoredDataValue::default(),
        }
    }
}

impl LogEncodeDecode for SimpleLogEntry {
    fn encode(&self, buf: &mut [u8]) -> Result<usize, LogEncodeDecodeError> {
        let data_length = self.data.serialize_into(&mut buf[0..]).map_err(|e| {
            error!(
                "Unable to encode log entry: {:?}. Because {:?}.",
                Debug2Format(&self),
                e
            );
            if e == SerializationError::BufferTooSmall {
                return LogEncodeDecodeError::BufferTooSmall;
            }
            LogEncodeDecodeError::EncodeFailed
        })?;

        Ok(data_length)
    }

    fn from_bytes(buf: &[u8]) -> Result<Self, LogEncodeDecodeError>
    where
        Self: Sized,
    {
        let mut s = SimpleLogEntry::default();
        s.data = StoredDataValue::deserialize_from(&buf).map_err(|e| {
            error!("Unable to decode data {}", e);
            LogEncodeDecodeError::DecodeFailed
        })?;
        Ok(s)
    }
}

#[derive(Debug, Copy, Clone)]
pub struct RetrievedLogEntry {
    pub timestamp: NaiveDateTime,
    pub data: [u8; DATA_BUFFER_SIZE],
}

impl RetrievedLogEntry {
    pub fn from_buffer(buffer: &[u8]) -> Result<Self, StorageError> {
        let timestamp;
        // Extract date components
        let year_lower = buffer[0] as u16;
        let year_upper = buffer[1] as u16;
        let year = year_lower | (year_upper << 8);
        let month = buffer[2] as u32;
        let day = buffer[3] as u32;

        // Extract time components
        let hour = buffer[4] as u32;
        let minute = buffer[5] as u32;
        let second = buffer[6] as u32;

        // Extract nanoseconds (stored in 3 bytes)
        let mut nano_bytes = [0u8; 4];
        nano_bytes[0..3].copy_from_slice(&buffer[7..10]);
        let nano = u32::from_le_bytes(nano_bytes);

        // Create NaiveDate and NaiveTime
        match chrono::NaiveDate::from_ymd_opt(year as i32, month, day) {
            Some(date) => {
                match chrono::NaiveTime::from_hms_nano_opt(hour, minute, second, nano) {
                    Some(time) => {
                        // Combine into a NaiveDateTime
                        timestamp = NaiveDateTime::new(date, time);
                    }
                    None => return Err(StorageError::DecodeError),
                }
            }
            None => return Err(StorageError::DecodeError),
        }

        // create result, copying in the data
        let mut s = Self {
            timestamp,
            data: [0; DATA_BUFFER_SIZE],
        };

        let data_len = s.data.len() - 10;
        s.data[0..data_len].copy_from_slice(&buffer[10..]);
        Ok(s)
    }
}

impl Default for RetrievedLogEntry {
    fn default() -> Self {
        Self {
            timestamp: NaiveDateTime::default(),
            data: [0u8; DATA_BUFFER_SIZE],
        }
    }
}
