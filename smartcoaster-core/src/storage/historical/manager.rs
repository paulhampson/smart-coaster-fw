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

use crate::logging::{Debug2Format, debug, error, info, trace, warn};
use crate::storage::StoredDataValue;
use crate::storage::error_log::{ERROR_LOG, ErrorKind};
use crate::storage::historical::messaging::{
    HistoricalLogChannel, HistoricalLogChannelPublisher, HistoricalLogMessage,
};
use crate::storage::historical::{DATA_BUFFER_SIZE, LogEncodeDecode, RetrievedLogEntry};
use crate::storage::settings::StorageError;
use crate::storage::storage_manager::{LogRecord, StorageManager, StoredLogConfig};
use chrono::{Datelike, NaiveDateTime, Timelike};
use core::fmt::Debug;
use core::ops::ControlFlow;
use embassy_futures::yield_now;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use heapless::Vec;
use heapless::spsc::Queue;

pub static LOG_STORE: LogManagerMutex = Mutex::new(HistoricalLogManager::new());

pub type LogManagerMutex = Mutex<CriticalSectionRawMutex, HistoricalLogManager>;

struct ReadLogQueueEntry {
    config: StoredLogConfig,
    start_timestamp: NaiveDateTime,
    log_channel: &'static HistoricalLogChannel,
}

impl ReadLogQueueEntry {
    fn new(
        config: &StoredLogConfig,
        start_timestamp: NaiveDateTime,
        log_channel: &'static HistoricalLogChannel,
    ) -> Self {
        Self {
            config: config.clone(),
            start_timestamp,
            log_channel,
        }
    }

    /// Reads an entry, if it is from the requested time or later.
    fn wanted_entry(&self, data: &[u8; DATA_BUFFER_SIZE]) -> Option<RetrievedLogEntry> {
        match RetrievedLogEntry::from_buffer(data) {
            Ok(entry) => (entry.timestamp >= self.start_timestamp).then_some(entry),
            Err(e) => {
                warn!("Leaving out a log entry: {}", Debug2Format(&e));
                None
            }
        }
    }
}

#[derive(Debug)]
struct WriteLogQueueEntry {
    config: StoredLogConfig,
    data: [u8; DATA_BUFFER_SIZE],
    entry_size: usize,
    clear: bool,
}

impl WriteLogQueueEntry {
    fn new(
        config: &StoredLogConfig,
        timestamp: NaiveDateTime,
        entry: impl LogEncodeDecode,
        clear: bool,
    ) -> Result<Self, StorageError> {
        let mut data = [0; DATA_BUFFER_SIZE];

        // Date part
        data[0] = timestamp.year() as u8; // Lower 8 bits of year
        data[1] = (timestamp.year() >> 8) as u8; // Upper 8 bits of year
        data[2] = timestamp.month() as u8;
        data[3] = timestamp.day() as u8;

        // Time part
        data[4] = timestamp.hour() as u8;
        data[5] = timestamp.minute() as u8;
        data[6] = timestamp.second() as u8;

        // Nanoseconds
        let nanos = timestamp.nanosecond();
        data[7..10].copy_from_slice(&nanos.to_le_bytes()[..3]); // Using only 3 bytes for nanos

        let ts_length = 10;

        let entry_size = ts_length
            + entry.encode(&mut data[ts_length..]).map_err(|_| {
                error!("Failed to encode.");
                StorageError::SaveError
            })?;

        Ok(Self {
            config: config.clone(),
            data,
            entry_size,
            clear,
        })
    }
}

pub struct HistoricalLogManager {
    log_write_queue: Queue<WriteLogQueueEntry, 8>,
    log_read_queue: Queue<ReadLogQueueEntry, 4>,
}

impl HistoricalLogManager {
    pub const fn new() -> Self {
        Self {
            log_write_queue: Queue::new(),
            log_read_queue: Queue::new(),
        }
    }

    pub fn queue_write(
        &mut self,
        config: &StoredLogConfig,
        timestamp: NaiveDateTime,
        entry: impl LogEncodeDecode,
        clear: bool,
    ) -> Result<(), StorageError> {
        let queue_entry = WriteLogQueueEntry::new(config, timestamp, entry, clear)?;

        self.log_write_queue.enqueue(queue_entry).map_err(|e| {
            error!("Error writing log queue entry: {:?}", Debug2Format(&e));
            ERROR_LOG.happen(ErrorKind::DrinkLogNotWritten);
            StorageError::SaveError
        })?;
        Ok(())
    }

    fn is_write_waiting(&self) -> bool {
        !self.log_write_queue.is_empty()
    }

    /// The place in the write queue of the first entry that no clear in the queue removes.
    fn first_after_clear(&self) -> usize {
        let entries = self.log_write_queue.iter().enumerate();
        let clears = entries.filter(|(_, entry)| entry.clear);
        clears.last().map_or(0, |(place, _)| place + 1)
    }

    /// The first entry from `place` on in the write queue that the request asks for. Moves `place` past it.
    fn next_wanted(
        &self,
        place: &mut usize,
        request: &ReadLogQueueEntry,
    ) -> Option<RetrievedLogEntry> {
        self.log_write_queue.iter().skip(*place).find_map(|entry| {
            *place += 1;
            request.wanted_entry(&entry.data)
        })
    }

    pub fn queue_read(
        &mut self,
        config: &StoredLogConfig,
        start_timestamp: NaiveDateTime,
        log_channel: &'static HistoricalLogChannel,
    ) -> Result<(), StorageError> {
        let queue_entry = ReadLogQueueEntry::new(config, start_timestamp, log_channel);
        trace!("Queueing storage read");
        self.log_read_queue.enqueue(queue_entry).map_err(|_| {
            error!("Error writing read log queue request entry");
            ERROR_LOG.happen(ErrorKind::DrinkLogNotRead);
            StorageError::RetrieveError
        })?;
        Ok(())
    }
}

/// Whether something is still to be written to the log, or a log is still to be cleared.
pub async fn is_log_write_waiting() -> bool {
    LOG_STORE.lock().await.is_write_waiting()
}

/// Does everything that has been asked of the log. After a failed write, the writes behind it wait for the next call.
///
/// `LOG_STORE` is locked only to take a request. Using the flash can take a while, and other tasks must be able to make
/// requests in that time.
pub async fn process_log_queues(nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>) {
    loop {
        let request = LOG_STORE.lock().await.log_write_queue.dequeue();
        let Some(request) = request else { break };
        trace!("Processing log write queue request");
        let result = if request.clear {
            clear_log(&request.config, nv_storage, true).await
        } else {
            write_entry(&request, nv_storage).await
        };
        if let Err(e) = result {
            error!("Error processing write log queue: {}", e);
            break;
        }
    }

    loop {
        let request = LOG_STORE.lock().await.log_read_queue.dequeue();
        let Some(request) = request else { break };
        trace!("Processing log read queue request");
        send_entries(&request, nv_storage).await;
    }
}

async fn write_entry(
    request: &WriteLogQueueEntry,
    nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
) -> Result<(), StorageError> {
    let data = &request.data[..request.entry_size];
    debug!("Writing log entry - {} bytes", data.len());
    let mut storage = nv_storage.lock().await;
    let written = storage.write_log_data(&request.config, data).await;
    written.inspect_err(|_| ERROR_LOG.happen(ErrorKind::DrinkLogNotWritten))?;
    debug!(
        "Remaining capacity - {} of {} bytes",
        storage.get_space_remaining(&request.config).await?,
        request.config.storage_range.len()
    );
    Ok(())
}

/// Erases a log. This can take many seconds, so meanwhile it answers read requests, if `answer_reads` is set.
///
/// If the power is lost on the way, `finish_interrupted_clear` does the rest at the next start.
async fn clear_log(
    config: &StoredLogConfig,
    nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
    answer_reads: bool,
) -> Result<(), StorageError> {
    info!("Clearing log data");
    if let Err(e) = mark_clear(nv_storage, true).await {
        // Clearing the log matters more
        warn!("A loss of power would leave a part of the log: {}", e);
    }
    let result = erase_and_answer(config, nv_storage, answer_reads).await;
    // Also after an error. The next start would otherwise erase what is logged from now on
    mark_clear(nv_storage, false).await?;
    result
}

async fn erase_and_answer(
    config: &StoredLogConfig,
    nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
    answer_reads: bool,
) -> Result<(), StorageError> {
    let mut sector = 0;
    while clear_sector(config, sector, nv_storage).await? {
        sector += 1;
        yield_now().await;
        if !answer_reads {
            continue;
        }
        loop {
            let request = LOG_STORE.lock().await.log_read_queue.dequeue();
            let Some(request) = request else { break };
            send_waiting_entries(&request).await;
        }
    }
    Ok(())
}

async fn clear_sector(
    config: &StoredLogConfig,
    sector: usize,
    nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
) -> Result<bool, StorageError> {
    let mut storage = nv_storage.lock().await;
    storage.clear_log_sector(config, sector).await
}

/// The key, next to the settings, that says whether a clear has begun and not ended. Coasters in use have it in flash.
const CLEAR_MARK_KEY: u16 = 12;

async fn mark_clear(
    nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
    is_clearing: bool,
) -> Result<(), StorageError> {
    let mark = StoredDataValue::SmallUInt(is_clearing.into());
    let mut storage = nv_storage.lock().await;
    storage.save_key_value_pair(CLEAR_MARK_KEY, mark).await
}

/// Clears the log if the power was lost during a clear. Call it at the start, before `move_former_log`.
///
/// Read requests are answered meanwhile. But if there are records in `former`, they count too, so requests have to wait
/// until those have been moved.
pub async fn finish_interrupted_clear(
    nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
    former: &StoredLogConfig,
    log: &StoredLogConfig,
) -> Result<(), StorageError> {
    let mut storage = nv_storage.lock().await;
    let mark = storage.read_key_value_pair(CLEAR_MARK_KEY).await?;
    if mark != Some(StoredDataValue::SmallUInt(1)) {
        return Ok(());
    }
    let mut is_former_empty = true;
    let look = async |_: &LogRecord| {
        is_former_empty = false;
        ControlFlow::Break(())
    };
    if storage.read_log(former, look).await.is_err() {
        // There may be some. The clear must not wait for a later start, which would erase newer records
        is_former_empty = false;
    }
    drop(storage);
    clear_log(log, nv_storage, is_former_empty).await
}

/// Answers a read request during a clear. The log counts as empty, but there can be new entries that wait to be written.
async fn send_waiting_entries(request: &ReadLogQueueEntry) {
    let publisher = request.log_channel.publisher().unwrap();
    let mut next = LOG_STORE.lock().await.first_after_clear();
    // Not locked while an entry is sent. Only this task takes entries out of the queue, so they keep their places
    loop {
        let entry = LOG_STORE.lock().await.next_wanted(&mut next, request);
        let Some(entry) = entry else { break };
        publisher.publish(HistoricalLogMessage::Record(entry)).await;
    }
    publisher.publish(HistoricalLogMessage::EndOfRead()).await;
}

/// Sends the entries from the requested time on. The clock can have been changed, so the entries need not be in order of
/// time, and each is checked.
async fn send_entries(
    request: &ReadLogQueueEntry,
    nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
) {
    let publisher: HistoricalLogChannelPublisher<'_> = request.log_channel.publisher().unwrap();
    let send = async |record: &LogRecord| {
        if let Some(entry) = request.wanted_entry(record.buffer()) {
            publisher.publish(HistoricalLogMessage::Record(entry)).await;
        }
        ControlFlow::Continue(())
    };
    let is_before = |record: &LogRecord| {
        RetrievedLogEntry::from_buffer(record.buffer())
            .is_ok_and(|entry| entry.timestamp < request.start_timestamp)
    };
    let mut storage = nv_storage.lock().await;
    let result = storage
        .read_log_from(&request.config, is_before, send)
        .await;
    drop(storage);
    let end = match result {
        Ok(()) => HistoricalLogMessage::EndOfRead(),
        Err(e) => {
            error!("Error reading the log: {}", e);
            ERROR_LOG.happen(ErrorKind::DrinkLogNotRead);
            HistoricalLogMessage::Error()
        }
    };
    publisher.publish(end).await;
}

/// Moves the records of `former`, the log of older firmware, to the end of `log`. Does nothing if there are none.
///
/// If the power is lost on the way, the next call carries on. `former` is erased only when all of it has been copied.
/// The storage is unlocked between steps, because the other tasks need it to start.
pub async fn move_former_log(
    nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
    former: &StoredLogConfig,
    log: &StoredLogConfig,
) -> Result<(), StorageError> {
    match find_records_to_move(nv_storage, former, log).await? {
        ToMove::Nothing => return Ok(()),
        ToMove::AllCopied => {}
        ToMove::From(first) => copy_records(nv_storage, former, log, first).await?,
    }
    erase_log(former, nv_storage).await?;
    info!("Moved the log of older firmware");
    Ok(())
}

enum ToMove {
    /// There is no former log
    Nothing,
    /// An earlier call has copied all records, but not erased them
    AllCopied,
    /// The records from this one on, counted from the oldest
    From(usize),
}

/// The records that this holds in RAM are not needed for copying, so it is a step of its own.
async fn find_records_to_move(
    nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
    former: &StoredLogConfig,
    log: &StoredLogConfig,
) -> Result<ToMove, StorageError> {
    let mut newest = None;
    let find_newest = async |record: &LogRecord| {
        newest = Some(*record);
        ControlFlow::Continue(())
    };
    nv_storage
        .lock()
        .await
        .read_log(former, find_newest)
        .await?;
    let Some(newest) = newest else {
        return Ok(ToMove::Nothing);
    };

    info!("Moving the log of older firmware");
    let (mut last_in_log, mut copied) = (None, false);
    let look_for_newest = async |record: &LogRecord| {
        last_in_log = Some(*record);
        copied |= *record == newest;
        ControlFlow::Continue(())
    };
    nv_storage
        .lock()
        .await
        .read_log(log, look_for_newest)
        .await?;
    if copied {
        return Ok(ToMove::AllCopied);
    }

    let mut next = 0;
    if let Some(last_in_log) = last_in_log {
        // If an earlier call was cut short, carry on after the last record that it copied
        let mut index = 0;
        let find_last = async |record: &LogRecord| {
            index += 1;
            if *record == last_in_log {
                next = index;
            }
            ControlFlow::Continue(())
        };
        nv_storage.lock().await.read_log(former, find_last).await?;
    } else {
        // No firmware has used this place, but what is there may not be erased flash
        erase_log(log, nv_storage).await?;
    }
    Ok(ToMove::From(next))
}

async fn copy_records(
    nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
    former: &StoredLogConfig,
    log: &StoredLogConfig,
    mut next: usize,
) -> Result<(), StorageError> {
    /// How many are kept in RAM on the way
    const BATCH: usize = 8;

    loop {
        let mut batch = Vec::<LogRecord, BATCH>::new();
        let mut index = 0;
        let take_batch = async |record: &LogRecord| {
            index += 1;
            if index > next && batch.push(*record).is_err() {
                return ControlFlow::Break(());
            }
            ControlFlow::Continue(())
        };
        nv_storage.lock().await.read_log(former, take_batch).await?;
        if batch.is_empty() {
            return Ok(());
        }
        for record in &batch {
            nv_storage
                .lock()
                .await
                .write_log_data(log, record.data())
                .await?;
        }
        next += batch.len();
        yield_now().await;
    }
}

/// Erases a log. Requests to read it wait until this is done.
async fn erase_log(
    log: &StoredLogConfig,
    nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
) -> Result<(), StorageError> {
    let mut sector = 0;
    while clear_sector(log, sector, nv_storage).await? {
        sector += 1;
        yield_now().await;
    }
    Ok(())
}
