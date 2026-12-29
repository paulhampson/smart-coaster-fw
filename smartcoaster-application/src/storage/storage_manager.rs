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

use core::cell::RefCell;
use core::ops::Range;
use defmt::trace;
use embassy_embedded_hal::adapter::BlockingAsync;
use embassy_embedded_hal::flash::partition::BlockingPartition;
use embassy_rp::flash;
use embassy_rp::peripherals::FLASH;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use embassy_time::{Duration, Timer};
use smartcoaster_core::storage::storage_manager::{
    StorageManager, StorageManagerSequentialStorage,
};

pub type BlockingFlash =
    embassy_rp::flash::Flash<'static, FLASH, flash::Blocking, { crate::FLASH_SIZE }>;

pub type BlockingAsyncPartition =
    BlockingAsync<BlockingPartition<'static, CriticalSectionRawMutex, BlockingFlash>>;

pub type StorageManagerMutex =
    Mutex<CriticalSectionRawMutex, StorageManagerSequentialStorage<BlockingAsyncPartition>>;

pub static NV_STORAGE: StorageManagerMutex =
    StorageManagerMutex::new(StorageManagerSequentialStorage::new());

pub async fn initialise_storage(
    flash_mutex: &'static mut embassy_sync::blocking_mutex::Mutex<
        CriticalSectionRawMutex,
        RefCell<BlockingFlash>,
    >,
    partition_range_in_flash: Range<u32>,
    settings_range_in_partition: Range<u32>,
) {
    let nvm_partition = BlockingPartition::new(
        flash_mutex,
        partition_range_in_flash.start,
        partition_range_in_flash.len() as u32,
    );
    let blocking_async_nvm_partition = BlockingAsync::new(nvm_partition);

    let mut nvm_storage = NV_STORAGE.lock().await;

    nvm_storage
        .initialise(blocking_async_nvm_partition, settings_range_in_partition)
        .await;
}

pub async fn wait_for_storage_initialisation() {
    trace!("Checking storage initialisation");
    loop {
        {
            let storage = NV_STORAGE.lock().await;
            if storage.is_initialized() {
                trace!("Storage now available");
                return;
            }
        }
        Timer::after(Duration::from_millis(200)).await;
    }
}
