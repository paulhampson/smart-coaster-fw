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

//! A coaster and a computer joined by a link in memory. The download loop, the host session, the firmware updater and
//! the swap at start-up are the real ones. Only the flash and the USB connection are stand-ins.

use core::cell::RefCell;
use core::convert::Infallible;
use core::future::poll_fn;
use core::pin::pin;
use core::task::{Context, Poll, Waker};
use embassy_boot::{
    AlignedBuffer, BlockingFirmwareUpdater, BootLoader, BootLoaderConfig, FirmwareUpdaterConfig,
};
use embedded_io_async::{Read, Write};
use embedded_storage::nor_flash::{
    ErrorType, NorFlash, NorFlashError, NorFlashErrorKind, ReadNorFlash,
};
use smartcoaster_bootloader_core::firmware_download::firmware_download;
use smartcoaster_host_core::{SessionHandlerError, SmartcoasterHostFirmwareLoader};
use smartcoaster_shared_utils::bootloader_screens::BootloaderStatusMessage;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

const SECTOR_SIZE: usize = 4096;
const ERASED: u8 = 0xFF;

/// Small partitions keep the tests quick. As on the coaster, the DFU partition is one sector larger than the active one.
pub const ACTIVE_SIZE: usize = 8 * SECTOR_SIZE;
pub const DFU_SIZE: usize = ACTIVE_SIZE + SECTOR_SIZE;

/// The largest USB packet, so the most that one read or write moves.
const PACKET_SIZE: usize = 64;

/// Flash kept in memory, with the RP2040's sector and write sizes. A clone is another handle to the same flash.
#[derive(Clone)]
struct RamFlash(Rc<RefCell<Vec<u8>>>);

#[derive(Debug)]
struct RamFlashError(NorFlashErrorKind);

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
    /// confirms that it started. Checks that `firmware` is what runs.
    pub fn assert_starts(&self, firmware: &[u8], when: &str) {
        let mut boot_loader = BootLoader::new(BootLoaderConfig {
            active: self.active.clone(),
            dfu: self.dfu.clone(),
            state: self.state.clone(),
        });
        let mut buffer = AlignedBuffer([0; SECTOR_SIZE]);
        boot_loader.prepare_boot(buffer.as_mut()).unwrap();

        let running = self.active.0.borrow();
        assert!(running.starts_with(firmware), "wrong firmware {when}");

        self.with_updater(|updater| updater.mark_booted().unwrap());
    }

    pub fn dfu_is_erased(&self) -> bool {
        self.dfu.0.borrow().iter().all(|&byte| byte == ERASED)
    }

    fn with_updater<T>(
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

/// A whole message, with its length prefix.
#[derive(Clone, Debug, PartialEq)]
pub enum Sent {
    ByHost(Vec<u8>),
    ByCoaster(Vec<u8>),
}

#[derive(Debug, PartialEq)]
pub enum CoasterResult {
    /// The loop returned, so the bootloader goes on to start the application.
    Finished,
    /// Waiting for a message that will not come.
    Waiting,
    /// The loop panicked. On the coaster that is a hard fault, which resets it.
    Reset(String),
}

#[derive(Debug, PartialEq)]
pub enum HostResult {
    Finished,
    Waiting,
    Failed(SessionHandlerError),
}

pub struct Transfer {
    pub coaster: CoasterResult,
    pub host: HostResult,
    /// Every message sent, whether or not it arrived.
    pub sent: Vec<Sent>,
    /// What the display was told to show.
    pub shown: Vec<BootloaderStatusMessage>,
}

/// The coaster's end of the link. A read waits if nothing has arrived, as the RP2040's USB driver does, even after the
/// cable is pulled out.
struct Receiver<'a>(&'a RefCell<VecDeque<u8>>);
struct Sender<'a>(&'a RefCell<Vec<u8>>);

impl embedded_io_async::ErrorType for Receiver<'_> {
    type Error = Infallible;
}

impl Read for Receiver<'_> {
    async fn read(&mut self, buffer: &mut [u8]) -> Result<usize, Infallible> {
        poll_fn(|_| {
            let mut waiting = self.0.borrow_mut();
            if waiting.is_empty() {
                return Poll::Pending;
            }
            let length = buffer.len().min(waiting.len()).min(PACKET_SIZE);
            for (to, from) in buffer.iter_mut().zip(waiting.drain(..length)) {
                *to = from;
            }
            Poll::Ready(Ok(length))
        })
        .await
    }
}

impl embedded_io_async::ErrorType for Sender<'_> {
    type Error = Infallible;
}

impl Write for Sender<'_> {
    async fn write(&mut self, bytes: &[u8]) -> Result<usize, Infallible> {
        let length = bytes.len().min(PACKET_SIZE);
        self.0.borrow_mut().extend(&bytes[..length]);
        Ok(length)
    }
}

/// Holds one session. `link` is given each message, and returns the messages that arrive in its place.
pub fn transfer(
    coaster: &Coaster,
    image: &[u8],
    mut link: impl FnMut(&Sent) -> Vec<Vec<u8>>,
) -> Transfer {
    type Loader = SmartcoasterHostFirmwareLoader<4096>;

    let to_coaster = RefCell::new(VecDeque::new());
    let from_coaster = RefCell::new(Vec::new());
    let shown = RefCell::new(Vec::new());
    let mut sent = Vec::new();
    let mut host_result = HostResult::Waiting;
    let mut coaster_result = CoasterResult::Waiting;

    coaster.with_updater(|updater| {
        let (mut sender, mut receiver) = (Sender(&from_coaster), Receiver(&to_coaster));
        let mut download = pin!(firmware_download(
            &mut sender,
            &mut receiver,
            updater,
            |status| shown.borrow_mut().push(status),
        ));
        let mut context = Context::from_waker(Waker::noop());

        let mut host = Loader::session_handler(Loader::new(image.to_vec()), &[]).ok();
        let mut for_host = VecDeque::new();
        loop {
            if let Some(bytes) = host.as_mut().and_then(Loader::get_bytes_to_send) {
                let message = Sent::ByHost(bytes.to_vec());
                to_coaster.borrow_mut().extend(link(&message).concat());
                sent.push(message);
            }

            if coaster_result == CoasterResult::Waiting {
                let poll = catch_unwind(AssertUnwindSafe(|| download.as_mut().poll(&mut context)));
                match poll {
                    Ok(Poll::Pending) => {}
                    Ok(Poll::Ready(())) => coaster_result = CoasterResult::Finished,
                    Err(panic) => {
                        let reason = panic.downcast_ref::<String>().cloned();
                        coaster_result = CoasterResult::Reset(reason.unwrap_or_default());
                    }
                }
            }
            for bytes in split_messages(&from_coaster.take()) {
                let message = Sent::ByCoaster(bytes);
                for_host.extend(link(&message));
                sent.push(message);
            }

            let (Some(session), Some(bytes)) = (host.take(), for_host.pop_front()) else {
                break;
            };
            match Loader::session_handler(session, &bytes) {
                Ok(session) if Loader::is_session_ended(&session) => {
                    host_result = HostResult::Finished;
                }
                Ok(session) => host = Some(session),
                Err(error) => host_result = HostResult::Failed(error),
            }
        }
    });

    Transfer {
        coaster: coaster_result,
        host: host_result,
        sent,
        shown: shown.into_inner(),
    }
}

/// A link that loses and changes nothing.
pub fn perfect_link(message: &Sent) -> Vec<Vec<u8>> {
    match message {
        Sent::ByHost(bytes) | Sent::ByCoaster(bytes) => vec![bytes.clone()],
    }
}

fn split_messages(mut bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut messages = Vec::new();
    while let [high, low, ..] = *bytes {
        let (message, rest) = bytes.split_at(2 + usize::from(u16::from_be_bytes([high, low])));
        messages.push(message.to_vec());
        bytes = rest;
    }
    messages
}
