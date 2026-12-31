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

mod util;

#[cfg(target_arch = "wasm32")]
pub mod wasm_bindings;

use circular_buffer::CircularBuffer;
use smartcoaster_messages::bootloader::builder::BootloaderMessagesBuilder;
use smartcoaster_messages::bootloader::{CHUNK_SIZE, MAX_IMAGE_SIZE};
use smartcoaster_messages::custom_data_types::{AsconHash256Bytes, VersionNumber};
use smartcoaster_messages::general::builder::GeneralMessagesBuilder;
use smartcoaster_messages::general::goodbye::GoodbyeReason;
use smartcoaster_messages::general::hello::SystemMode::Bootloader;
use smartcoaster_messages::image_version;
use smartcoaster_messages::protocol_schema::{
    PROTOCOL_SCHEMA, RELEASED_PROTOCOL_SCHEMA, schema_of,
};
use smartcoaster_messages::{BootloaderMessages, GeneralMessages, decode_framed_message};
use std::io::BufRead;
use std::time::Duration;

pub use smartcoaster_messages::FrameError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionHandlerError {
    FramingError(FrameError),
    RxBufferNotEnoughSpace,
    UnexpectedMessage,
    IncorrectDeviceMode,
    SessionEnded,
    ChunkRequestOutOfBounds,
    /// The coaster received the whole image, but its hash was wrong. The coaster keeps its old firmware.
    ImageRejected,
    /// There is no firmware to send. Nothing is sent to the coaster.
    EmptyImage,
    /// The image is larger than the space for it on the coaster. Either nothing was sent, or the coaster refused it.
    ImageTooLarge,
    /// The coaster asked for chunks of this many bytes, which do not fit in a `ChunkResp`.
    UnsupportedChunkSize(u32),
    /// The coaster sent a message that this code does not know or expect, and its protocol is newer.
    CoasterIsNewer,
}

impl From<FrameError> for SessionHandlerError {
    fn from(err: FrameError) -> Self {
        SessionHandlerError::FramingError(err)
    }
}

/// What both tools say when nothing arrives within `silence_limit`.
pub const NO_ANSWER_MESSAGE: &str = "The coaster did not answer. Turn it off, then turn it on again with the button held, \
     and try again.";

/// The coaster answers each message in well under a second, except the last chunk.
const USUAL_SILENCE_LIMIT: Duration = Duration::from_secs(10);

/// After the last chunk, a coaster that rejects the image first erases 2 MB of flash. That took 24 s on a real one.
const LAST_CHUNK_SILENCE_LIMIT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub max_chunks: u32,
    /// How many chunks have been sent. A chunk that is sent again is not counted again.
    pub current_chunk: u32,
}

#[derive(Debug)]
enum HostSessionState {
    Start,
    WaitingHelloResp,
    WaitingReadyToDownloadResp,
    ChunkTransfer,
    Done,
}

pub struct SmartcoasterHostFirmwareLoader<const BUFFER_SIZE: usize> {
    firmware_bytes: Vec<u8>,
    session_state: HostSessionState,
    tx_message_buffer: [u8; BUFFER_SIZE],
    tx_valid_bytes_size: usize,
    rx_message_buffer: CircularBuffer<BUFFER_SIZE, u8>,
    download_progress: Progress,
    chunk_size: usize,
    /// The schema number of the coaster's protocol.
    coaster_schema: u16,
}

impl<const BUFFER_SIZE: usize> SmartcoasterHostFirmwareLoader<BUFFER_SIZE> {
    pub fn new(firmware_bytes: Vec<u8>) -> Self {
        Self {
            firmware_bytes,
            session_state: HostSessionState::Start,
            tx_message_buffer: [0u8; BUFFER_SIZE],
            tx_valid_bytes_size: 0,
            rx_message_buffer: CircularBuffer::<BUFFER_SIZE, u8>::new(),
            download_progress: Progress {
                max_chunks: 0,
                current_chunk: 0,
            },
            chunk_size: 0,
            coaster_schema: RELEASED_PROTOCOL_SCHEMA,
        }
    }

    pub fn session_handler(
        mut session: SmartcoasterHostFirmwareLoader<BUFFER_SIZE>,
        incoming_bytes: &[u8],
    ) -> Result<SmartcoasterHostFirmwareLoader<BUFFER_SIZE>, SessionHandlerError> {
        if incoming_bytes.len() + session.rx_message_buffer.len()
            > session.rx_message_buffer.capacity()
        {
            return Err(SessionHandlerError::RxBufferNotEnoughSpace);
        }
        log::trace!(
            "Called with {} new bytes, {} bytes in buffer",
            incoming_bytes.len(),
            session.rx_message_buffer.len()
        );
        session.rx_message_buffer.extend_from_slice(incoming_bytes);
        session.rx_message_buffer.make_contiguous();

        log::trace!("Session state: {:?}", session.session_state);

        match session.session_state {
            HostSessionState::Start => {
                if session.firmware_bytes.is_empty() {
                    return Err(SessionHandlerError::EmptyImage);
                }
                if session.firmware_bytes.len() > MAX_IMAGE_SIZE {
                    return Err(SessionHandlerError::ImageTooLarge);
                }
                let hello = GeneralMessagesBuilder::new().hello();
                session.tx_valid_bytes_size =
                    smartcoaster_messages::frame_message(&hello, &mut session.tx_message_buffer)?;
                session.session_state = HostSessionState::WaitingHelloResp;
                log::trace!("Generated hello message, waiting for response");
            }
            HostSessionState::WaitingHelloResp => {
                let (received, _) = session.rx_message_buffer.as_slices();
                // The end of an earlier session that was cut off can arrive first, and can start in the middle of a
                // message. So the answer to Hello is looked for from every byte
                let answer = (0..received.len()).find_map(|start| {
                    match decode_framed_message(&received[start..]) {
                        Ok((length, GeneralMessages::HelloResp(hello_resp))) => {
                            Some((start + length, hello_resp))
                        }
                        _ => None,
                    }
                });
                let Some((consumed_bytes_count, hello_resp)) = answer else {
                    log::trace!("No hello response yet in {} bytes", received.len());
                    return Ok(session);
                };
                log::trace!("Consumed {} bytes from rx buffer", consumed_bytes_count);
                session.rx_message_buffer.consume(consumed_bytes_count);

                log::trace!("Received hello response: {:?}", hello_resp);
                session.coaster_schema = schema_of(hello_resp.protocol_schema);
                log::debug!(
                    "Update protocol: coaster {}, this tool {}",
                    session.coaster_schema,
                    PROTOCOL_SCHEMA
                );
                if hello_resp.mode != Bootloader {
                    return Err(SessionHandlerError::IncorrectDeviceMode);
                }

                let image_size_bytes = session.firmware_bytes.len() as u32;
                log::trace!("Firmware image size: {} bytes", image_size_bytes);

                log::trace!("Calculating Ascon-Hash256...");
                let hash_bytes = util::calculate_ascon_hash256(session.firmware_bytes.as_slice());
                let hash = AsconHash256Bytes::from_bytes(hash_bytes);
                log::trace!("Hash calculated successfully");

                // An image that does not hold its version is sent as 0.0.0
                let version = image_version::find(&session.firmware_bytes)
                    .unwrap_or(VersionNumber::new(0, 0, 0));

                // Create and send a ReadyToDownload message
                log::trace!("Creating ReadyToDownload message...");
                let ready_to_download = BootloaderMessagesBuilder::new()
                    .ready_to_download()
                    .image_size_bytes(image_size_bytes)
                    .version(version)
                    .hash(hash)
                    .protocol_schema(PROTOCOL_SCHEMA)
                    .build();

                log::trace!("ReadyToDownload message: {:?}", ready_to_download);

                session.tx_valid_bytes_size = smartcoaster_messages::frame_message(
                    &ready_to_download,
                    &mut session.tx_message_buffer,
                )?;

                session.session_state = HostSessionState::WaitingReadyToDownloadResp;
            }
            HostSessionState::WaitingReadyToDownloadResp => {
                let (message_buffer, _) = session.rx_message_buffer.as_slices();
                // If an earlier session was cut off after its Hello, the coaster answers Hello twice
                if let Ok((length, GeneralMessages::HelloResp(_))) =
                    decode_framed_message(message_buffer)
                {
                    log::trace!("Ignored a second hello response");
                    session.rx_message_buffer.consume(length);
                    return SmartcoasterHostFirmwareLoader::session_handler(session, &[]);
                }
                let (consumed_bytes_count, message) =
                    match smartcoaster_messages::decode_framed_message(message_buffer) {
                        Ok(result) => result,
                        Err(FrameError::BufferTooSmall(expected_len)) => {
                            log::trace!("Need {expected_len} bytes to decode");
                            return Ok(session);
                        }
                        Err(e) => return Err(session.not_understood(e.into())),
                    };
                log::trace!("Consumed {} bytes from rx buffer", consumed_bytes_count);
                session.rx_message_buffer.consume(consumed_bytes_count);

                match message {
                    smartcoaster_messages::BootloaderMessages::ReadyToDownloadResponse(
                        ready_to_download_resp,
                    ) => {
                        log::trace!(
                            "Received ready to download response: {:?}",
                            ready_to_download_resp
                        );
                        let chunk_size = ready_to_download_resp.desired_chunk_size;
                        if !(1..=CHUNK_SIZE as u32).contains(&chunk_size) {
                            return Err(SessionHandlerError::UnsupportedChunkSize(chunk_size));
                        }
                        session.chunk_size = chunk_size as usize;
                        session.download_progress.max_chunks =
                            session.firmware_bytes.len().div_ceil(session.chunk_size) as u32;
                        session.session_state = HostSessionState::ChunkTransfer;
                        session.tx_valid_bytes_size = 0;
                    }
                    BootloaderMessages::Goodbye(goodbye)
                        if goodbye.reason == GoodbyeReason::ImageTooLarge =>
                    {
                        return Err(SessionHandlerError::ImageTooLarge);
                    }
                    _ => {
                        log::trace!("Unexpected message: {:?}", message);
                        return Err(session.not_understood(SessionHandlerError::UnexpectedMessage));
                    }
                }
            }
            HostSessionState::ChunkTransfer => {
                let (message_buffer, _) = session.rx_message_buffer.as_slices();
                let (consumed_bytes_count, message) =
                    match smartcoaster_messages::decode_framed_message(message_buffer) {
                        Ok(result) => result,
                        Err(FrameError::BufferTooSmall(expected_len)) => {
                            log::trace!("Need {expected_len} bytes to decode");
                            return Ok(session);
                        }
                        Err(e) => return Err(session.not_understood(e.into())),
                    };
                log::trace!("Consumed {} bytes from rx buffer", consumed_bytes_count);
                session.rx_message_buffer.consume(consumed_bytes_count);

                match message {
                    smartcoaster_messages::BootloaderMessages::ChunkReq(chunk_req) => {
                        log::trace!(
                            "Received ChunkReq for chunk number: {}",
                            chunk_req.chunk_number
                        );

                        // Verify we have data for this chunk. This comes before the offset is worked out, because
                        // the offset of a very high number does not fit in the 32-bit `usize` of the web page
                        let total_chunks = session.download_progress.max_chunks;
                        if chunk_req.chunk_number >= total_chunks {
                            log::error!(
                                "Chunk request out of bounds: chunk {} of {}",
                                chunk_req.chunk_number,
                                total_chunks
                            );
                            return Err(SessionHandlerError::ChunkRequestOutOfBounds);
                        }

                        // Calculate byte offset
                        let byte_offset = (chunk_req.chunk_number as usize) * session.chunk_size;

                        // Prepare chunk data (pad with zeros if needed)
                        let mut chunk_data = [0u8; CHUNK_SIZE];
                        let available_bytes = std::cmp::min(
                            session.chunk_size,
                            session.firmware_bytes.len() - byte_offset,
                        );
                        chunk_data[..available_bytes].copy_from_slice(
                            &session.firmware_bytes[byte_offset..byte_offset + available_bytes],
                        );

                        log::trace!(
                            "Sending {} bytes from offset {}",
                            available_bytes,
                            byte_offset
                        );

                        // Build and send ChunkResp
                        let chunk_resp = BootloaderMessagesBuilder::new()
                            .chunk_resp()
                            .chunk_number(chunk_req.chunk_number)
                            .chunk_data(chunk_data)
                            .build();

                        log::trace!("Generating ChunkResp for chunk {}", chunk_req.chunk_number);
                        session.tx_valid_bytes_size = smartcoaster_messages::frame_message(
                            &chunk_resp,
                            &mut session.tx_message_buffer,
                        )?;
                        log::trace!(
                            "ChunkResp for chunk is {} bytes",
                            session.tx_valid_bytes_size
                        );
                        session.download_progress.current_chunk = chunk_req.chunk_number + 1;
                    }
                    BootloaderMessages::Goodbye(goodbye) => {
                        log::trace!("Received Goodbye message: {:?}", goodbye);
                        match goodbye.reason {
                            GoodbyeReason::InstallingNewFirmware => {
                                session.tx_valid_bytes_size = 0;
                                session.session_state = HostSessionState::Done;
                            }
                            GoodbyeReason::DownloadHashMismatch => {
                                return Err(SessionHandlerError::ImageRejected);
                            }
                            GoodbyeReason::ImageTooLarge => {
                                return Err(SessionHandlerError::ImageTooLarge);
                            }
                        }
                    }
                    _ => {
                        log::trace!("Unexpected message: {:?}", message);
                        return Err(session.not_understood(SessionHandlerError::UnexpectedMessage));
                    }
                }
            }
            HostSessionState::Done => {
                return Err(SessionHandlerError::SessionEnded);
            }
        }
        log::trace!("Session actions completed");

        if session.rx_message_buffer.len() > 0 {
            log::trace!(
                "{} more bytes in rx buffer, calling session_handler again",
                session.rx_message_buffer.len()
            );
            let empty_buffer = [0u8; 0];
            let updated_session =
                SmartcoasterHostFirmwareLoader::session_handler(session, &empty_buffer)?;
            return Ok(updated_session);
        }

        Ok(session)
    }

    /// The error for a message that this code does not know or expect. A newer coaster is the likely reason, if it is one.
    fn not_understood(&self, error: SessionHandlerError) -> SessionHandlerError {
        if self.coaster_schema > PROTOCOL_SCHEMA {
            log::trace!("From a newer coaster: {error:?}");
            SessionHandlerError::CoasterIsNewer
        } else {
            error
        }
    }

    pub fn get_bytes_to_send(
        session: &mut SmartcoasterHostFirmwareLoader<BUFFER_SIZE>,
    ) -> Option<&[u8]> {
        if session.tx_valid_bytes_size > 0 {
            log::trace!("Returning {} bytes to send", session.tx_valid_bytes_size);
            let message_size = session.tx_valid_bytes_size;
            session.tx_valid_bytes_size = 0;
            return Some(&session.tx_message_buffer[..message_size]);
        }
        log::trace!("Nothing to send");
        None
    }

    pub fn get_chunk_progress(session: &SmartcoasterHostFirmwareLoader<BUFFER_SIZE>) -> Progress {
        session.download_progress
    }

    /// How long the coaster can be silent before the caller should give up. Measured from the last bytes received.
    pub fn silence_limit(session: &SmartcoasterHostFirmwareLoader<BUFFER_SIZE>) -> Duration {
        let progress = session.download_progress;
        if progress.max_chunks > 0 && progress.current_chunk == progress.max_chunks {
            LAST_CHUNK_SILENCE_LIMIT
        } else {
            USUAL_SILENCE_LIMIT
        }
    }

    pub fn is_session_ended(session: &SmartcoasterHostFirmwareLoader<BUFFER_SIZE>) -> bool {
        match session.session_state {
            HostSessionState::Done => true,
            _ => false,
        }
    }
}
