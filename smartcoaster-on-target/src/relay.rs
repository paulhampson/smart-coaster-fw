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

//! Stands between the command-line tool and the coaster, and changes what the tool announces about an image.

use crate::tool::Announced;
use serialport::{SerialPort, TTYPort};
use smartcoaster_messages::bootloader::MAX_IMAGE_SIZE;
use smartcoaster_messages::custom_data_types::AsconHash256Bytes;
use smartcoaster_messages::{BootloaderMessages, decode_framed_message, frame_message};
use std::io::{ErrorKind, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Puts messages together that arrive in pieces.
#[derive(Default)]
pub struct Messages(Vec<u8>);

impl Messages {
    /// Adds what has arrived, and gives the messages that are now whole, each with its length in front.
    pub fn add(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        self.0.extend(bytes);
        let mut messages = Vec::new();
        while let [high, low, ..] = self.0[..] {
            let length = 2 + usize::from(u16::from_be_bytes([high, low]));
            if self.0.len() < length {
                break;
            }
            messages.push(self.0.drain(..length).collect());
        }
        messages
    }
}

/// The message as the coaster gets it. Only the announcement of an image changes.
pub fn changed(message: Vec<u8>, announced: Announced) -> Vec<u8> {
    let Ok((_, BootloaderMessages::ReadyToDownload(mut ready))) = decode_framed_message(&message)
    else {
        return message;
    };
    match announced {
        Announced::Right => return message,
        Announced::TooLarge => ready.image_size_bytes = MAX_IMAGE_SIZE as u32 + 1,
        Announced::WrongHash => ready.hash = AsconHash256Bytes::from_bytes([0x55; 32]),
    }
    let mut buffer = [0; 1024];
    let message = BootloaderMessages::ReadyToDownload(ready);
    let length = frame_message(&message, &mut buffer).expect("the message fits");
    buffer[..length].to_vec()
}

pub fn asks_for_chunk(message: &[u8]) -> bool {
    matches!(
        decode_framed_message(message),
        Ok((_, BootloaderMessages::ChunkReq(_)))
    )
}

/// Runs until it is dropped.
pub struct Relay {
    /// The port for the tool. It must stay open, or the other end sees that the connection has closed
    tool: TTYPort,
    is_done: Arc<AtomicBool>,
    asked_for_chunk: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Relay {
    pub fn start(coaster: Box<dyn SerialPort>, announced: Announced) -> Result<Self, String> {
        const WAIT: Duration = Duration::from_millis(2);
        let failed = |e| format!("cannot start the relay to the coaster: {e}");
        let (mut ours, tool) = TTYPort::pair().map_err(failed)?;
        let mut coaster = coaster;
        ours.set_timeout(WAIT).map_err(failed)?;
        coaster.set_timeout(WAIT).map_err(failed)?;

        let is_done = Arc::new(AtomicBool::new(false));
        let asked_for_chunk = Arc::new(AtomicBool::new(false));
        let thread = thread::spawn({
            let (is_done, asked_for_chunk) = (is_done.clone(), asked_for_chunk.clone());
            move || {
                let (mut from_tool, mut from_coaster) = (Messages::default(), Messages::default());
                // If a port fails, the tool gets no answer, and reports that
                while !is_done.load(Ordering::Relaxed) {
                    let Ok(bytes) = read(&mut ours) else { return };
                    for message in from_tool.add(&bytes) {
                        if coaster.write_all(&changed(message, announced)).is_err() {
                            return;
                        }
                    }
                    let Ok(bytes) = read(&mut coaster) else {
                        return;
                    };
                    if from_coaster.add(&bytes).iter().any(|m| asks_for_chunk(m)) {
                        asked_for_chunk.store(true, Ordering::Relaxed);
                    }
                    if ours.write_all(&bytes).is_err() {
                        return;
                    }
                }
            }
        });
        Ok(Self {
            tool,
            is_done,
            asked_for_chunk,
            thread: Some(thread),
        })
    }

    pub fn port(&self) -> Result<String, String> {
        self.tool.name().ok_or("the relay has no port".into())
    }

    pub fn asked_for_chunk(&self) -> bool {
        self.asked_for_chunk.load(Ordering::Relaxed)
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.is_done.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Gives nothing if nothing has arrived.
fn read(port: &mut (impl Read + ?Sized)) -> std::io::Result<Vec<u8>> {
    let mut bytes = [0; 1024];
    match port.read(&mut bytes) {
        Ok(length) => Ok(bytes[..length].to_vec()),
        Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted) => {
            Ok(Vec::new())
        }
        Err(e) => Err(e),
    }
}
