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

use crate::released;
use core::cell::RefCell;
use core::convert::Infallible;
use core::future::poll_fn;
use core::pin::Pin;
use core::task::{Context, Poll, Waker};
use embassy_boot::BlockingFirmwareUpdater;
use embedded_io_async::{Read, Write};
use smartcoaster_bootloader_core::firmware_download::firmware_download;
use smartcoaster_bootloader_sim::STATE_WRITE_SIZE;
pub use smartcoaster_bootloader_sim::{ACTIVE_SIZE, Coaster, DFU_SIZE};
use smartcoaster_host_core::{SessionHandlerError, SmartcoasterHostFirmwareLoader};
use smartcoaster_messages::custom_data_types::VersionNumber;
use smartcoaster_shared_utils::bootloader_screens::BootloaderStatusMessage;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

/// The largest USB packet, so the most that one read or write moves.
const PACKET_SIZE: usize = 64;

/// A whole message, with its length prefix.
#[derive(Clone, Debug, PartialEq)]
pub enum Sent {
    ByHost(Vec<u8>),
    ByCoaster(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum CoasterResult {
    /// The loop returned, so the bootloader goes on to start the application.
    Finished,
    /// Waiting for a message that will not come.
    Waiting,
    /// The loop panicked. On the coaster that is a hard fault, which resets it.
    Reset(String),
}

#[derive(Debug, PartialEq)]
pub enum HostResult<E = SessionHandlerError> {
    Finished,
    Waiting,
    Failed(E),
}

/// The host's end of a session.
pub trait Host: Sized {
    type Error;

    /// Gives `None` if the host refuses the image itself.
    fn start(image: &[u8]) -> Option<Self>;
    fn receive(self, bytes: &[u8]) -> Result<Self, Self::Error>;
    fn bytes_to_send(&mut self) -> Option<&[u8]>;
    fn is_ended(&self) -> bool;
}

pub type NewHost = SmartcoasterHostFirmwareLoader<4096>;
/// The host session in the tools of release v2026.1.0.
pub type ReleasedHost = released::host_session::SmartcoasterHostFirmwareLoader<4096>;

/// Both have functions with the same names.
macro_rules! host {
    ($host:ty, $error:ty) => {
        impl Host for $host {
            type Error = $error;

            fn start(image: &[u8]) -> Option<Self> {
                Self::session_handler(Self::new(image.to_vec()), &[]).ok()
            }

            fn receive(self, bytes: &[u8]) -> Result<Self, Self::Error> {
                Self::session_handler(self, bytes)
            }

            fn bytes_to_send(&mut self) -> Option<&[u8]> {
                Self::get_bytes_to_send(self)
            }

            fn is_ended(&self) -> bool {
                Self::is_session_ended(self)
            }
        }
    };
}
host!(NewHost, SessionHandlerError);
host!(ReleasedHost, released::host_session::SessionHandlerError);

pub struct Transfer<E = SessionHandlerError> {
    pub coaster: CoasterResult,
    pub host: HostResult<E>,
    /// Every message sent, whether or not it arrived.
    pub sent: Vec<Sent>,
    /// What the display was told to show.
    pub shown: Vec<BootloaderStatusMessage>,
}

type ShowStatus = Box<dyn Fn(BootloaderStatusMessage)>;

/// The coaster's end of the link. A read waits if nothing has arrived, as the RP2040's USB driver does, even after the
/// cable is pulled out.
struct Receiver(Rc<RefCell<VecDeque<u8>>>);
struct Sender(Rc<RefCell<Vec<u8>>>);

impl embedded_io_async::ErrorType for Receiver {
    type Error = Infallible;
}

impl Read for Receiver {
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

impl embedded_io_async::ErrorType for Sender {
    type Error = Infallible;
}

impl Write for Sender {
    async fn write(&mut self, bytes: &[u8]) -> Result<usize, Infallible> {
        let length = bytes.len().min(PACKET_SIZE);
        self.0.borrow_mut().extend(&bytes[..length]);
        Ok(length)
    }
}

/// A coaster in update mode, from when it starts to wait for a host until the download loop ends.
pub struct UpdateMode<'c> {
    download: Pin<Box<dyn Future<Output = ()> + 'c>>,
    result: CoasterResult,
    to_coaster: Rc<RefCell<VecDeque<u8>>>,
    from_coaster: Rc<RefCell<Vec<u8>>>,
    shown: Rc<RefCell<Vec<BootloaderStatusMessage>>>,
}

impl<'c> UpdateMode<'c> {
    pub fn start(coaster: &'c Coaster, bootloader_version: VersionNumber) -> Self {
        Self::with_loop(async move |mut sender, mut receiver, show_status| {
            firmware_download(
                &mut sender,
                &mut receiver,
                coaster.updater_config(),
                &mut [0; STATE_WRITE_SIZE],
                ACTIVE_SIZE,
                bootloader_version,
                show_status,
            )
            .await;
        })
    }

    /// As `start`, with the download loop of release v2026.1.0.
    pub fn start_released(coaster: &'c Coaster) -> Self {
        Self::with_loop(async move |mut sender, mut receiver, show_status| {
            let mut aligned = [0; STATE_WRITE_SIZE];
            let mut updater = BlockingFirmwareUpdater::new(coaster.updater_config(), &mut aligned);
            released::download_loop::firmware_download(
                &mut sender,
                &mut receiver,
                &mut updater,
                show_status,
            )
            .await;
        })
    }

    fn with_loop(download: impl AsyncFnOnce(Sender, Receiver, ShowStatus) + 'c) -> Self {
        let to_coaster = Rc::new(RefCell::new(VecDeque::new()));
        let from_coaster = Rc::new(RefCell::new(Vec::new()));
        let shown = Rc::new(RefCell::new(Vec::new()));
        let sender = Sender(from_coaster.clone());
        let receiver = Receiver(to_coaster.clone());
        let to_show = shown.clone();
        let show_status: ShowStatus = Box::new(move |status| to_show.borrow_mut().push(status));
        Self {
            download: Box::pin(async move { download(sender, receiver, show_status).await }),
            result: CoasterResult::Waiting,
            to_coaster,
            from_coaster,
            shown,
        }
    }

    /// Holds one session with a new host. `unread` is what the coaster sent to the host before it, which this host
    /// receives first. `link` is given each message, and returns the messages that arrive in its place.
    pub fn session(
        &mut self,
        image: &[u8],
        unread: Vec<u8>,
        link: impl FnMut(&Sent) -> Vec<Vec<u8>>,
    ) -> Transfer {
        self.session_with::<NewHost>(image, unread, link)
    }

    /// As `session`, with the given kind of host.
    pub fn session_with<H: Host>(
        &mut self,
        image: &[u8],
        unread: Vec<u8>,
        mut link: impl FnMut(&Sent) -> Vec<Vec<u8>>,
    ) -> Transfer<H::Error> {
        let mut context = Context::from_waker(Waker::noop());
        let mut sent = Vec::new();
        let mut host_result = HostResult::Waiting;
        let mut host = H::start(image);
        let mut for_host = VecDeque::from([unread]);
        for_host.retain(|bytes| !bytes.is_empty());
        loop {
            if let Some(bytes) = host.as_mut().and_then(H::bytes_to_send) {
                let message = Sent::ByHost(bytes.to_vec());
                self.to_coaster.borrow_mut().extend(link(&message).concat());
                sent.push(message);
            }

            if self.result == CoasterResult::Waiting {
                let download = self.download.as_mut();
                match catch_unwind(AssertUnwindSafe(|| download.poll(&mut context))) {
                    Ok(Poll::Pending) => {}
                    Ok(Poll::Ready(())) => self.result = CoasterResult::Finished,
                    Err(panic) => {
                        let reason = panic.downcast_ref::<String>().cloned();
                        self.result = CoasterResult::Reset(reason.unwrap_or_default());
                    }
                }
            }
            for bytes in split_messages(&self.from_coaster.take()) {
                let message = Sent::ByCoaster(bytes);
                for_host.extend(link(&message));
                sent.push(message);
            }

            let (Some(session), Some(bytes)) = (host.take(), for_host.pop_front()) else {
                break;
            };
            match session.receive(&bytes) {
                Ok(session) if session.is_ended() => {
                    host_result = HostResult::Finished;
                }
                Ok(session) => host = Some(session),
                Err(error) => host_result = HostResult::Failed(error),
            }
        }

        Transfer {
            coaster: self.result.clone(),
            host: host_result,
            sent,
            shown: self.shown.take(),
        }
    }

    /// Holds a session with a host that is stopped when it has sent this many bytes. Returns what the coaster sent
    /// after that, which the host did not read.
    pub fn interrupted_session(&mut self, image: &[u8], bytes_from_host: usize) -> Vec<u8> {
        let mut left = bytes_from_host;
        let mut unread = Vec::new();
        self.session(image, Vec::new(), |message| match message {
            Sent::ByHost(bytes) => {
                let length = bytes.len().min(left);
                left -= length;
                vec![bytes[..length].to_vec()]
            }
            Sent::ByCoaster(bytes) if left == 0 => {
                unread.extend(bytes);
                vec![]
            }
            Sent::ByCoaster(_) => perfect_link(message),
        });
        unread
    }
}

/// Holds one session, with a bootloader that gives its version as 0.0.0, as released ones do. `link` is given each
/// message, and returns the messages that arrive in its place.
pub fn transfer(
    coaster: &Coaster,
    image: &[u8],
    link: impl FnMut(&Sent) -> Vec<Vec<u8>>,
) -> Transfer {
    transfer_from(VersionNumber::new(0, 0, 0), coaster, image, link)
}

/// As `transfer`, with a bootloader of the given version.
pub fn transfer_from(
    bootloader_version: VersionNumber,
    coaster: &Coaster,
    image: &[u8],
    link: impl FnMut(&Sent) -> Vec<Vec<u8>>,
) -> Transfer {
    UpdateMode::start(coaster, bootloader_version).session(image, Vec::new(), link)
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
