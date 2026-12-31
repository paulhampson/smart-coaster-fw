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

use crate::logging::{Debug2Format, warn};
use crate::rtc::accessor::RtcAccessor;
use crate::storage::StoredDataValue;
use crate::storage::historical::manager::LOG_STORE;
use crate::storage::historical::messaging::HistoricalLogChannel;
use crate::storage::historical::{LogEncodeDecode, SimpleLogEntry};
use crate::storage::storage_manager::StoredLogConfig;
use chrono::NaiveDateTime;

pub struct HistoricalLogAccessor {
    log_config: StoredLogConfig,
    rtc_accessor: RtcAccessor,
}

impl HistoricalLogAccessor {
    pub fn new(log_config: StoredLogConfig) -> HistoricalLogAccessor {
        HistoricalLogAccessor {
            log_config,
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

    /// Logs data with the time that it belongs to. Waiting for the log can take a while, so the time may be in the past.
    pub async fn log_data(&mut self, timestamp: NaiveDateTime, data: impl LogEncodeDecode) {
        let mut log_store = LOG_STORE.lock().await;

        let _ = log_store
            .queue_write(&self.log_config, timestamp, data, false)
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
