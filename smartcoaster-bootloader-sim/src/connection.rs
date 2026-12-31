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

//! Runs the download loop on an ordinary blocking connection, such as a serial port or a pipe.

use crate::{ACTIVE_SIZE, Coaster, STATE_WRITE_SIZE};
use core::convert::Infallible;
use core::future::pending;
use core::pin::pin;
use core::task::{Context, Poll, Waker};
use smartcoaster_bootloader_core::firmware_download::firmware_download;
use smartcoaster_messages::custom_data_types::{AsconHash256Bytes, VersionNumber};
use smartcoaster_messages::{BootloaderMessages, decode_framed_message, frame_message};
use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Result, Write};

/// What released bootloaders send as their version.
const RELEASED_VERSION: VersionNumber = VersionNumber::new(0, 0, 0);

#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// The download loop returned, so the bootloader goes on to start the application.
    Finished,
    /// The connection closed first. The coaster would wait until its power is turned off.
    LinkLost,
}

impl Coaster {
    /// Receives firmware until the download loop returns or the connection closes.
    pub fn download(&self, from_host: impl Read, to_host: impl Write) -> Outcome {
        let (mut sender, mut receiver) = (Sender(to_host), Receiver(from_host));
        let mut aligned = [0; STATE_WRITE_SIZE];
        let download = pin!(firmware_download(
            &mut sender,
            &mut receiver,
            self.updater_config(),
            &mut aligned,
            ACTIVE_SIZE,
            RELEASED_VERSION,
            |_| {}
        ));
        // Reads and writes block, so the loop stops only when it returns or the connection has closed
        match download.poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(()) => Outcome::Finished,
            Poll::Pending => Outcome::LinkLost,
        }
    }
}

struct Receiver<R>(R);
struct Sender<W>(W);

impl<R> embedded_io_async::ErrorType for Receiver<R> {
    type Error = Infallible;
}

impl<R: Read> embedded_io_async::Read for Receiver<R> {
    async fn read(&mut self, buffer: &mut [u8]) -> core::result::Result<usize, Infallible> {
        loop {
            match self.0.read(buffer) {
                Ok(length) if length > 0 => return Ok(length),
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
                _ => pending().await,
            }
        }
    }
}

impl<W> embedded_io_async::ErrorType for Sender<W> {
    type Error = Infallible;
}

impl<W: Write> embedded_io_async::Write for Sender<W> {
    async fn write(&mut self, bytes: &[u8]) -> core::result::Result<usize, Infallible> {
        if self
            .0
            .write_all(bytes)
            .and_then(|()| self.0.flush())
            .is_err()
        {
            pending().await
        }
        Ok(bytes.len())
    }
}

/// Changes the image hash that the host sends, so that the coaster rejects the image.
pub struct WrongHash<R> {
    from_host: R,
    received: Vec<u8>,
    ready: VecDeque<u8>,
}

impl<R: Read> WrongHash<R> {
    pub fn new(from_host: R) -> Self {
        Self {
            from_host,
            received: Vec::new(),
            ready: VecDeque::new(),
        }
    }
}

impl<R: Read> Read for WrongHash<R> {
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
        while self.ready.is_empty() {
            let mut bytes = [0; 1024];
            let length = self.from_host.read(&mut bytes)?;
            if length == 0 {
                return Ok(0);
            }
            self.received.extend(&bytes[..length]);

            while let [high, low, ..] = self.received[..] {
                let length = 2 + usize::from(u16::from_be_bytes([high, low]));
                if self.received.len() < length {
                    break;
                }
                let message: Vec<u8> = self.received.drain(..length).collect();
                self.ready.extend(with_wrong_hash(message));
            }
        }
        self.ready.read(buffer)
    }
}

fn with_wrong_hash(message: Vec<u8>) -> Vec<u8> {
    match decode_framed_message(&message) {
        Ok((_, BootloaderMessages::ReadyToDownload(mut ready))) => {
            ready.hash = AsconHash256Bytes::from_bytes([0x55; 32]);
            let mut buffer = [0; 1024];
            let length = frame_message(&BootloaderMessages::ReadyToDownload(ready), &mut buffer)
                .expect("the message fits");
            buffer[..length].to_vec()
        }
        _ => message,
    }
}
