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

use crate::storage::historical::log_config::Logs;
use crate::storage::historical::manager::{LOG_STORE, MAX_READ_CHUNK_SIZE};
use chrono::NaiveDateTime;
use defmt::{Debug2Format, warn};
use smartcoaster_core::rtc::accessor::RtcAccessor;
use smartcoaster_core::storage::StoredDataValue;
use smartcoaster_core::storage::historical::messaging::HistoricalLogChannel;
use smartcoaster_core::storage::historical::{LogEncodeDecode, RetrievedLogEntry, SimpleLogEntry};
use smartcoaster_core::storage::storage_manager::StoredLogConfig;

pub struct RetrievedLogChunk {
    pub entries: [RetrievedLogEntry; MAX_READ_CHUNK_SIZE],
    pub count: usize,
}

pub struct HistoricalLogAccessor {
    log_config: StoredLogConfig,
    rtc_accessor: RtcAccessor,
}

impl HistoricalLogAccessor {
    pub fn new(log: Logs) -> HistoricalLogAccessor {
        HistoricalLogAccessor {
            log_config: log.get_config(),
            rtc_accessor: RtcAccessor::new().unwrap(),
        }
    }

    pub async fn log_simple_data(&mut self, data: StoredDataValue) {
        let mut log_store = LOG_STORE.lock().await;
        let log_entry = SimpleLogEntry { data };

        let _ = log_store
            .queue_write(
                &self.log_config,
                self.rtc_accessor.get_date_time(),
                log_entry,
                false,
            )
            .map_err(|e| warn!("Unable to write to log queue: {}", Debug2Format(&e)));
    }

    pub async fn log_data(&mut self, data: impl LogEncodeDecode) {
        let mut log_store = LOG_STORE.lock().await;

        let _ = log_store
            .queue_write(
                &self.log_config,
                self.rtc_accessor.get_date_time(),
                data,
                false,
            )
            .map_err(|e| warn!("Unable to write to log queue: {}", Debug2Format(&e)));
    }

    pub async fn get_log_data_after_timestamp(
        &self,
        start_timestamp: NaiveDateTime,
        log_channel: &'static HistoricalLogChannel,
    ) {
        let mut log_store = LOG_STORE.lock().await;
        let _ = log_store.queue_read(&self.log_config, start_timestamp, log_channel);
    }

    pub async fn clear_log(&mut self) {
        let mut log_store = LOG_STORE.lock().await;
        let _ = log_store.queue_write(
            &self.log_config,
            self.rtc_accessor.get_date_time(),
            SimpleLogEntry::default(),
            true,
        );
    }
}
