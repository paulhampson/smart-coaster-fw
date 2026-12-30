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

//! The coaster's flash, with the real firmware updater and the real swap at start-up.

use embassy_boot::{
    AlignedBuffer, BlockingFirmwareUpdater, BootLoader, BootLoaderConfig, FirmwareUpdaterConfig,
};
use embedded_storage::nor_flash::{
    ErrorType, NorFlash, NorFlashError, NorFlashErrorKind, ReadNorFlash,
};
use std::cell::RefCell;
use std::rc::Rc;

const SECTOR_SIZE: usize = 4096;
const ERASED: u8 = 0xFF;

/// Small partitions keep the tests quick. As on the coaster, the DFU partition is one sector larger than the active one.
pub const ACTIVE_SIZE: usize = 8 * SECTOR_SIZE;
pub const DFU_SIZE: usize = ACTIVE_SIZE + SECTOR_SIZE;

/// Flash kept in memory, with the RP2040's sector and write sizes. A clone is another handle to the same flash.
#[derive(Clone)]
pub struct RamFlash(Rc<RefCell<Vec<u8>>>);

#[derive(Debug)]
pub struct RamFlashError(NorFlashErrorKind);

impl NorFlashError for RamFlashError {
    fn kind(&self) -> NorFlashErrorKind {
        self.0
    }
}

impl RamFlash {
    fn new(size: usize) -> Self {
        Self(Rc::new(RefCell::new(vec![ERASED; size])))
    }

    fn on_range<T>(
        &self,
        start: u32,
        length: usize,
        action: impl FnOnce(&mut [u8]) -> T,
    ) -> Result<T, RamFlashError> {
        let start = start as usize;
        let mut flash = self.0.borrow_mut();
        let range = flash.get_mut(start..start + length);
        range
            .map(action)
            .ok_or(RamFlashError(NorFlashErrorKind::OutOfBounds))
    }
}

impl ErrorType for RamFlash {
    type Error = RamFlashError;
}

impl ReadNorFlash for RamFlash {
    const READ_SIZE: usize = 1;

    fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), RamFlashError> {
        self.on_range(offset, bytes.len(), |flash| bytes.copy_from_slice(flash))
    }

    fn capacity(&self) -> usize {
        self.0.borrow().len()
    }
}

impl NorFlash for RamFlash {
    const WRITE_SIZE: usize = 1;
    const ERASE_SIZE: usize = SECTOR_SIZE;

    fn erase(&mut self, from: u32, to: u32) -> Result<(), RamFlashError> {
        if !(from as usize).is_multiple_of(SECTOR_SIZE)
            || !(to as usize).is_multiple_of(SECTOR_SIZE)
        {
            return Err(RamFlashError(NorFlashErrorKind::NotAligned));
        }
        self.on_range(from, (to - from) as usize, |flash| flash.fill(ERASED))
    }

    fn write(&mut self, offset: u32, bytes: &[u8]) -> Result<(), RamFlashError> {
        self.on_range(offset, bytes.len(), |flash| {
            if flash.iter().any(|&byte| byte != ERASED) {
                return Err(RamFlashError(NorFlashErrorKind::Other));
            }
            flash.copy_from_slice(bytes);
            Ok(())
        })?
    }
}

/// The coaster's flash, which is all that is left of it when the power goes off.
pub struct Coaster {
    active: RamFlash,
    dfu: RamFlash,
    state: RamFlash,
}

impl Coaster {
    /// A coaster that is running `firmware`.
    pub fn running(firmware: &[u8]) -> Self {
        let mut active = RamFlash::new(ACTIVE_SIZE);
        active.write(0, firmware).unwrap();
        Self {
            active,
            dfu: RamFlash::new(DFU_SIZE),
            state: RamFlash::new(SECTOR_SIZE),
        }
    }

    /// Turns the coaster on without holding the button. The bootloader swaps in an accepted image, and the application
    /// confirms that it started. Returns what is in the application's flash.
    pub fn start(&self) -> Vec<u8> {
        let running = self.start_without_confirming();
        self.with_updater(|updater| updater.mark_booted().unwrap());
        running
    }

    /// As `start`, but the application stops before it confirms that it started.
    pub fn start_without_confirming(&self) -> Vec<u8> {
        let mut boot_loader = BootLoader::new(BootLoaderConfig {
            active: self.active.clone(),
            dfu: self.dfu.clone(),
            state: self.state.clone(),
        });
        let mut buffer = AlignedBuffer([0; SECTOR_SIZE]);
        boot_loader.prepare_boot(buffer.as_mut()).unwrap();
        self.active.0.borrow().clone()
    }

    /// Turns the coaster on, and checks that `firmware` is what runs.
    pub fn assert_starts(&self, firmware: &[u8], when: &str) {
        assert!(self.start().starts_with(firmware), "wrong firmware {when}");
    }

    pub fn dfu_is_erased(&self) -> bool {
        self.dfu.0.borrow().iter().all(|&byte| byte == ERASED)
    }

    /// Gives `action` the updater that the bootloader uses.
    pub fn with_updater<T>(
        &self,
        action: impl FnOnce(&mut BlockingFirmwareUpdater<RamFlash, RamFlash>) -> T,
    ) -> T {
        let config = FirmwareUpdaterConfig {
            dfu: self.dfu.clone(),
            state: self.state.clone(),
        };
        let mut aligned = AlignedBuffer([0; RamFlash::WRITE_SIZE]);
        action(&mut BlockingFirmwareUpdater::new(config, &mut aligned.0))
    }
}
