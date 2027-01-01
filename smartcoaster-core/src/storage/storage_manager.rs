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

use crate::logging::{Debug2Format, debug, error, trace, warn};
use crate::storage::historical::DATA_BUFFER_SIZE;
use crate::storage::settings::StorageError;
use core::future::Future;
use core::ops::{ControlFlow, Range};
use embassy_futures::yield_now;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use embassy_time::{Duration, Timer};
use embedded_storage_async::nor_flash::{ErrorType, NorFlash, ReadNorFlash};
use sequential_storage::cache::{NoCache, PageStateCache};
use sequential_storage::map;
use sequential_storage::map::Value;

#[derive(Debug, Clone)]
pub struct StoredLogConfig {
    pub storage_range: Range<u32>,
    pub allow_overwrite_old: bool,
}

/// The most sectors that a log can have
pub const MAX_LOG_SECTORS: usize = 512;

/// One record of a log, as it is in flash
#[derive(Clone, Copy, PartialEq)]
pub struct LogRecord {
    /// Zeros follow the record
    buffer: [u8; DATA_BUFFER_SIZE],
    length: usize,
}

impl LogRecord {
    pub fn buffer(&self) -> &[u8; DATA_BUFFER_SIZE] {
        &self.buffer
    }

    pub fn data(&self) -> &[u8] {
        &self.buffer[..self.length]
    }
}

pub trait StorageManager {
    fn is_initialized(&self) -> bool;
    fn clear_data(&mut self) -> impl Future<Output = Result<(), StorageError>>;
    fn save_key_value_pair<'d, V: Value<'d>>(
        &mut self,
        key: u16,
        value: V,
    ) -> impl Future<Output = Result<(), StorageError>>;
    fn read_key_value_pair<V>(
        &mut self,
        key: u16,
    ) -> impl Future<Output = Result<Option<V>, StorageError>>
    where
        for<'a> V: Value<'a>;

    /// Stores a value in an area of its own, apart from the settings. It takes the place of an earlier value. The key
    /// 0xFFFF cannot be used.
    fn store_in_map(
        &mut self,
        area: &Range<u32>,
        key: u16,
        value: &[u8],
    ) -> impl Future<Output = Result<(), StorageError>>;

    /// Gives every value in such an area to `visit`. Earlier values of a key can be among them, before the latest one.
    fn read_map(
        &mut self,
        area: &Range<u32>,
        visit: impl FnMut(u16, &[u8]),
    ) -> impl Future<Output = Result<(), StorageError>>;

    fn write_log_data(
        &mut self,
        config: &StoredLogConfig,
        data: &[u8],
    ) -> impl Future<Output = Result<(), StorageError>>;

    /// Erases one sector of a log, unless it is empty already. Gives `false` if the log has no sector with this number.
    ///
    /// Interrupts are off during an erase, so a log must not be erased in one go.
    fn clear_log_sector(
        &mut self,
        config: &StoredLogConfig,
        sector: usize,
    ) -> impl Future<Output = Result<bool, StorageError>>;

    /// Erases a log. Other tasks can run after each sector.
    fn clear_log_data(
        &mut self,
        config: &StoredLogConfig,
    ) -> impl Future<Output = Result<(), StorageError>>;

    /// Gives the records of a log to `visit`, from the oldest to the newest, until it breaks. Other tasks can run after
    /// each sector.
    ///
    /// It starts with the newest sector whose first record is one that `is_before` accepts, or else with the oldest
    /// sector. The records at the start of that sector can still be before the ones that are wanted. Reading a whole
    /// log can take many seconds.
    fn read_log_from(
        &mut self,
        config: &StoredLogConfig,
        is_before: impl Fn(&LogRecord) -> bool,
        visit: impl AsyncFnMut(&LogRecord) -> ControlFlow<()>,
    ) -> impl Future<Output = Result<(), StorageError>>;

    /// Gives every record of a log to `visit`, from the oldest to the newest, until it breaks.
    fn read_log(
        &mut self,
        config: &StoredLogConfig,
        visit: impl AsyncFnMut(&LogRecord) -> ControlFlow<()>,
    ) -> impl Future<Output = Result<(), StorageError>>;

    fn get_space_remaining(
        &mut self,
        config: &StoredLogConfig,
    ) -> impl Future<Output = Result<u32, StorageError>>;

    fn get_log_items(
        &mut self,
        config: &StoredLogConfig,
        start: usize,
        count: usize,
        buf: &mut [[u8; DATA_BUFFER_SIZE]],
    ) -> impl Future<Output = Result<usize, StorageError>>;
}

pub struct StorageManagerSequentialStorage<F>
where
    F: NorFlash,
{
    flash: Option<F>,
    key_value_range: Option<Range<u32>>,
    flash_cache: NoCache,
    storage_initialised: bool,
}

impl<F> StorageManagerSequentialStorage<F>
where
    F: NorFlash,
{
    pub const fn new() -> Self {
        Self {
            flash: None,
            key_value_range: None,
            flash_cache: NoCache::new(),
            storage_initialised: false,
        }
    }

    pub async fn initialise(&mut self, flash: F, settings_range_in_partition: Range<u32>) {
        self.flash = Some(flash);
        self.key_value_range = Some(settings_range_in_partition);
        debug!(
            "Storage initialising. KeyValue flash address range: 0x{:x} to 0x{:x}, flash size: {}",
            self.key_value_range.clone().unwrap().start,
            self.key_value_range.clone().unwrap().end,
            self.flash.as_ref().unwrap().capacity(),
        );

        self.storage_initialised = true;
        debug!("Storage initialised");
    }
}

/// No value is stored with this key
const UNUSED_KEY: u16 = u16::MAX;

/// How many sectors to look into before other tasks can run
const SECTORS_PER_TURN: usize = 16;

/// The sector that is being filled, or the empty one that is next. It is found in the same way as in
/// `sequential_storage`, which does not tell: a byte at each end of a sector is written when it is first used and when it
/// is full.
async fn find_newest_sector<F: NorFlash>(
    flash: &mut F,
    config: &StoredLogConfig,
) -> Result<usize, StorageError> {
    // This repairs a log in which an erase was cut short. The cache would go past its end if the log were larger
    assert!(config.storage_range.len() <= MAX_LOG_SECTORS * F::ERASE_SIZE);
    let mut cache = PageStateCache::<MAX_LOG_SECTORS>::new();
    sequential_storage::queue::iter(flash, config.storage_range.clone(), &mut cache)
        .await
        .map_err(|_| {
            error!("Unable to open a log");
            StorageError::RetrieveError
        })?;

    let mut first_empty = None;
    let starts = config.storage_range.clone().step_by(F::ERASE_SIZE);
    for (sector, start) in starts.enumerate() {
        if !is_marked(flash, start).await? {
            first_empty = first_empty.or(Some(sector));
        } else if !is_marked(flash, start + F::ERASE_SIZE as u32 - 1).await? {
            return Ok(sector);
        }
    }
    first_empty.ok_or(StorageError::RetrieveError)
}

async fn is_marked<F: NorFlash>(flash: &mut F, address: u32) -> Result<bool, StorageError> {
    let mut marker = [0; 1];
    flash.read(address, &mut marker).await.map_err(|_| {
        error!("Unable to read a log sector.");
        StorageError::RetrieveError
    })?;
    Ok(marker[0].count_zeros() >= 4)
}

/// Some sectors of a log in the order of time, as if they were a log of their own. The last one is always the sector that
/// is being filled, because `sequential_storage` takes a log in which every sector is full as damaged.
struct LogWindow<'a, F> {
    flash: &'a mut F,
    config: &'a StoredLogConfig,
    first: usize,
    newest: usize,
    sectors: usize,
}

impl<'a, F: NorFlash> LogWindow<'a, F> {
    /// From `back` sectors before the newest one, to the newest one.
    fn new(flash: &'a mut F, config: &'a StoredLogConfig, newest: usize, back: usize) -> Self {
        let log_sectors = config.storage_range.len() / F::ERASE_SIZE;
        Self {
            flash,
            config,
            first: (newest + log_sectors - back) % log_sectors,
            newest,
            sectors: back + 1,
        }
    }

    /// Where a place in the window is in flash.
    fn address(&self, offset: u32) -> u32 {
        let sector_size = F::ERASE_SIZE as u32;
        let log_sectors = self.config.storage_range.len() / F::ERASE_SIZE;
        let sector = (offset / sector_size) as usize;
        let sector = if sector + 1 == self.sectors {
            self.newest
        } else {
            (self.first + sector) % log_sectors
        };
        self.config.storage_range.start + sector as u32 * sector_size + offset % sector_size
    }

    /// Gives each record to `visit`, from the oldest to the newest, until it breaks.
    async fn visit(
        mut self,
        mut visit: impl AsyncFnMut(&LogRecord) -> ControlFlow<()>,
    ) -> Result<(), StorageError> {
        let range = 0..self.capacity() as u32;
        let mut cache = PageStateCache::<MAX_LOG_SECTORS>::new();
        let mut records = sequential_storage::queue::iter(&mut self, range, &mut cache)
            .await
            .map_err(|_| {
                error!("Unable to get iterator for NVM queue");
                StorageError::RetrieveError
            })?;

        let mut bytes_read = 0;
        loop {
            let mut buffer = [0; DATA_BUFFER_SIZE];
            let entry = records.next(&mut buffer).await.map_err(|_| {
                error!("Failed to read a log record");
                StorageError::RetrieveError
            })?;
            let Some(entry) = entry else {
                return Ok(());
            };
            let length = entry.len();
            if visit(&LogRecord { buffer, length }).await.is_break() {
                return Ok(());
            }
            bytes_read += length;
            if bytes_read >= F::ERASE_SIZE {
                bytes_read = 0;
                yield_now().await;
            }
        }
    }
}

impl<F: NorFlash> ErrorType for LogWindow<'_, F> {
    type Error = F::Error;
}

/// `sequential_storage` never reads, writes or erases across the end of a sector.
impl<F: NorFlash> ReadNorFlash for LogWindow<'_, F> {
    const READ_SIZE: usize = F::READ_SIZE;

    async fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), Self::Error> {
        self.flash.read(self.address(offset), bytes).await
    }

    fn capacity(&self) -> usize {
        self.sectors * F::ERASE_SIZE
    }
}

impl<F: NorFlash> NorFlash for LogWindow<'_, F> {
    const WRITE_SIZE: usize = F::WRITE_SIZE;
    const ERASE_SIZE: usize = F::ERASE_SIZE;

    async fn erase(&mut self, from: u32, to: u32) -> Result<(), Self::Error> {
        let start = self.address(from);
        self.flash.erase(start, start + (to - from)).await
    }

    async fn write(&mut self, offset: u32, bytes: &[u8]) -> Result<(), Self::Error> {
        self.flash.write(self.address(offset), bytes).await
    }
}

impl<F> StorageManager for StorageManagerSequentialStorage<F>
where
    F: NorFlash,
{
    fn is_initialized(&self) -> bool {
        trace!(
            "Flash set: {}, storage range set: {}, init flag: {}",
            self.flash.is_some(),
            self.key_value_range.is_some(),
            self.storage_initialised
        );
        self.flash.is_some() && self.key_value_range.is_some() && self.storage_initialised
    }

    async fn clear_data(&mut self) -> Result<(), StorageError> {
        if !(self.flash.is_some() && self.key_value_range.is_some()) {
            warn!("Trying to clear data before storage is configured");
            return Err(StorageError::NotInitialized);
        }
        let flash = self.flash.as_mut().unwrap();
        let storage_range = self.key_value_range.clone().unwrap().clone();
        sequential_storage::erase_all(flash, storage_range)
            .await
            .map_err(|_| {
                warn!("Unable to erase storage.");
                StorageError::EraseError
            })?;

        Ok(())
    }

    async fn save_key_value_pair<'d, V: Value<'d>>(
        &mut self,
        key: u16,
        value: V,
    ) -> Result<(), StorageError> {
        // Storage management layer requires a buffer to work with. It must be big enough to
        // serialize the biggest value of your storage type in,
        // rounded up  to word alignment of the flash. Some kinds of internal flash may require
        // this buffer to be aligned in RAM as well.
        let mut data_buffer = [0; DATA_BUFFER_SIZE];

        if !self.is_initialized() {
            error!("Trying to save to storage before initialisation");
            return Err(StorageError::NotInitialized);
        }

        let flash = self.flash.as_mut().unwrap();
        let storage_range = self.key_value_range.clone().unwrap().clone();

        map::store_item(
            flash,
            storage_range,
            &mut self.flash_cache,
            &mut data_buffer,
            &key,
            &value,
        )
        .await
        .map_err(|_| {
            warn!("Unable to save key/value.");
            StorageError::SaveError
        })?;

        Ok(())
    }

    async fn read_key_value_pair<V>(&mut self, key: u16) -> Result<Option<V>, StorageError>
    where
        for<'a> V: Value<'a>,
    {
        let mut data_buffer = [0; DATA_BUFFER_SIZE];

        if !(self.flash.is_some() && self.key_value_range.is_some()) {
            error!("Trying to load from storage before initialisation");
            return Err(StorageError::NotInitialized);
        }

        let flash = self.flash.as_mut().unwrap();
        let storage_range = self.key_value_range.clone().unwrap().clone();

        let value = map::fetch_item(
            flash,
            storage_range,
            &mut self.flash_cache,
            &mut data_buffer,
            &key,
        )
        .await
        .map_err(|_| {
            warn!("Unable to read key value pair data.");
            StorageError::RetrieveError
        })?;
        Ok(value)
    }

    async fn store_in_map(
        &mut self,
        area: &Range<u32>,
        key: u16,
        value: &[u8],
    ) -> Result<(), StorageError> {
        let Some(flash) = self.flash.as_mut() else {
            error!("Trying to save to storage before initialisation");
            return Err(StorageError::NotInitialized);
        };
        let mut buffer = [0; DATA_BUFFER_SIZE];
        map::store_item(
            flash,
            area.clone(),
            &mut NoCache::new(),
            &mut buffer,
            &key,
            &value,
        )
        .await
        .map_err(|e| {
            warn!("Unable to save a value: {:?}", Debug2Format(&e));
            StorageError::SaveError
        })
    }

    async fn read_map(
        &mut self,
        area: &Range<u32>,
        mut visit: impl FnMut(u16, &[u8]),
    ) -> Result<(), StorageError> {
        let Some(flash) = self.flash.as_mut() else {
            error!("Trying to read from storage before initialisation");
            return Err(StorageError::NotInitialized);
        };
        let failed = |e| {
            warn!("Unable to read the values: {:?}", Debug2Format(&e));
            StorageError::RetrieveError
        };
        let mut buffer = [0; DATA_BUFFER_SIZE];
        let mut cache = NoCache::new();
        // Looking for a key that is not there goes through every sector, and repairs one that was being erased when the
        // power was lost. Reading all values does not, and fails at such a sector
        map::fetch_item::<_, &[u8], _>(flash, area.clone(), &mut cache, &mut buffer, &UNUSED_KEY)
            .await
            .map_err(failed)?;
        let mut values =
            map::fetch_all_items::<u16, _, _>(flash, area.clone(), &mut cache, &mut buffer)
                .await
                .map_err(failed)?;
        while let Some((key, value)) = values
            .next::<u16, &[u8]>(&mut buffer)
            .await
            .map_err(failed)?
        {
            visit(key, value);
        }
        Ok(())
    }

    async fn write_log_data(
        &mut self,
        config: &StoredLogConfig,
        data: &[u8],
    ) -> Result<(), StorageError> {
        if !self.flash.is_some() {
            error!("Trying to read from storage before initialisation");
            return Err(StorageError::NotInitialized);
        }

        let flash = self.flash.as_mut().unwrap();
        sequential_storage::queue::push(
            flash,
            config.storage_range.clone(),
            &mut NoCache::new(),
            data,
            config.allow_overwrite_old,
        )
        .await
        .map_err(|e| {
            warn!("Unable to write log data: {:?}", Debug2Format(&e));
            StorageError::SaveError
        })?;
        Ok(())
    }

    async fn clear_log_sector(
        &mut self,
        config: &StoredLogConfig,
        sector: usize,
    ) -> Result<bool, StorageError> {
        let Some(flash) = self.flash.as_mut() else {
            error!("Trying to clear a log before initialisation");
            return Err(StorageError::NotInitialized);
        };
        let sector_size = F::ERASE_SIZE as u32;
        let start = config.storage_range.start + sector as u32 * sector_size;
        let end = start + sector_size;
        if end > config.storage_range.end {
            return Ok(false);
        }

        let mut buffer = [0; DATA_BUFFER_SIZE];
        for offset in (start..end).step_by(buffer.len()) {
            flash.read(offset, &mut buffer).await.map_err(|_| {
                error!("Unable to read a log sector.");
                StorageError::RetrieveError
            })?;
            if buffer != [0xFF; DATA_BUFFER_SIZE] {
                flash.erase(start, end).await.map_err(|_| {
                    error!("Unable to erase data.");
                    StorageError::EraseError
                })?;
                break;
            }
        }
        Ok(true)
    }

    async fn clear_log_data(&mut self, config: &StoredLogConfig) -> Result<(), StorageError> {
        let mut sector = 0;
        while self.clear_log_sector(config, sector).await? {
            sector += 1;
            yield_now().await;
        }
        Ok(())
    }

    async fn read_log(
        &mut self,
        config: &StoredLogConfig,
        visit: impl AsyncFnMut(&LogRecord) -> ControlFlow<()>,
    ) -> Result<(), StorageError> {
        let Some(flash) = self.flash.as_mut() else {
            error!("Trying to read a log before initialisation");
            return Err(StorageError::NotInitialized);
        };
        let newest = find_newest_sector(flash, config).await?;
        let sectors = config.storage_range.len() / F::ERASE_SIZE;
        LogWindow::new(flash, config, newest, sectors - 1)
            .visit(visit)
            .await
    }

    async fn read_log_from(
        &mut self,
        config: &StoredLogConfig,
        is_before: impl Fn(&LogRecord) -> bool,
        visit: impl AsyncFnMut(&LogRecord) -> ControlFlow<()>,
    ) -> Result<(), StorageError> {
        let Some(flash) = self.flash.as_mut() else {
            error!("Trying to read a log before initialisation");
            return Err(StorageError::NotInitialized);
        };
        let newest = find_newest_sector(flash, config).await?;
        yield_now().await;

        let mut start = 0;
        for back in 0..config.storage_range.len() / F::ERASE_SIZE {
            let mut found = false;
            let look = async |record: &LogRecord| {
                found = is_before(record);
                ControlFlow::Break(())
            };
            // Only the first record is needed, so leave out the sectors in between
            let mut window = LogWindow::new(flash, config, newest, back);
            window.sectors = window.sectors.min(2);
            if back > 0 && !is_marked(window.flash, window.address(0)).await? {
                // Nothing older has been written
                break;
            }
            window.visit(look).await?;
            start = back;
            if found {
                break;
            }
            if back % SECTORS_PER_TURN == SECTORS_PER_TURN - 1 {
                yield_now().await;
            }
        }
        LogWindow::new(flash, config, newest, start)
            .visit(visit)
            .await
    }

    async fn get_space_remaining(&mut self, config: &StoredLogConfig) -> Result<u32, StorageError> {
        let flash = self.flash.as_mut().unwrap();
        sequential_storage::queue::space_left(
            flash,
            config.storage_range.clone(),
            &mut NoCache::new(),
        )
        .await
        .map_err(|_| {
            warn!("Unable to get remaining space.");
            StorageError::CapacityCheckError
        })
    }

    async fn get_log_items(
        &mut self,
        config: &StoredLogConfig,
        start: usize,
        count: usize,
        buf: &mut [[u8; DATA_BUFFER_SIZE]],
    ) -> Result<usize, StorageError> {
        trace!("Getting log items start = {}, max count = {}", start, count);
        let flash = self.flash.as_mut().unwrap();
        let mut cache = NoCache::new();
        let mut storage_iter =
            sequential_storage::queue::iter(flash, config.storage_range.clone(), &mut cache)
                .await
                .map_err(|_| {
                    error!("Unable to get iterator for NVM queue");
                    StorageError::RetrieveError
                })?;

        let mut retrieved_count = 0;
        let mut index = 0;

        // skip entries
        while index < start {
            let mut temp_buf = [0; DATA_BUFFER_SIZE];
            let entry = storage_iter.next(&mut temp_buf).await.map_err(|_| {
                error!("Failed to read while skipping entries");
                StorageError::RetrieveError
            })?;
            if entry.is_none() {
                break;
            }
            index += 1;
        }

        // retrieve entries
        while index < start + count {
            let entry = storage_iter
                .next(&mut buf[retrieved_count])
                .await
                .map_err(|_| {
                    error!("Failed to read while retrieving entries");
                    StorageError::RetrieveError
                })?;
            if entry.is_none() {
                break;
            }
            retrieved_count += 1;
            index += 1;
        }

        trace!("Retrieved {} entries", retrieved_count);
        Ok(retrieved_count)
    }
}

pub(crate) const INITIALISATION_CHECK_INTERVAL: Duration = Duration::from_millis(200);

/// Checks something in a mutex without waiting for it in the mutex's own queue.
///
/// That queue has room for one task. If there are two, they keep waking each other until the mutex is free. When both run
/// at a higher priority than the task that has the mutex, and on the same core, that task never runs again.
pub(crate) async fn is_ready<T>(
    mutex: &Mutex<CriticalSectionRawMutex, T>,
    check: impl Fn(&T) -> bool,
) -> bool {
    loop {
        if let Ok(value) = mutex.try_lock() {
            return check(&value);
        }
        Timer::after(Duration::from_millis(5)).await;
    }
}

pub async fn wait_for_storage_initialisation(
    nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
) {
    trace!("Checking storage initialisation");
    while !is_ready(nv_storage, |storage| storage.is_initialized()).await {
        Timer::after(INITIALISATION_CHECK_INTERVAL).await;
    }
    trace!("Storage now available");
}
