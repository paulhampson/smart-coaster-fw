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

use crate::logging::trace;
use embedded_io_async::{Read, Write};
use minicbor::Decode;
use smartcoaster_messages::frame_message;
use smartcoaster_messages::general::builder::GeneralMessagesBuilder;

#[derive(Debug)]
pub enum ReceiveError {
    /// Not a fault: the host started a session.
    Hello,
    ReadError,
    DecodeError,
    MessageTooLarge,
}

#[derive(Debug)]
pub enum SendError {
    EncodeError,
    UsbError,
    MessageTooLarge,
}

/// Reads CBOR messages with length-prefixed framing.
///
/// Message format: [length_high_byte][length_low_byte][cbor_data...]
/// where length is the size of the CBOR data in bytes (big-endian u16)
///
/// It also looks for `Hello` at every byte, not only where a message should start. A host tool that was stopped in the
/// middle of a message is followed by one that starts with `Hello`. The bytes of `Hello` cannot appear inside another
/// message from the host, because the encoding puts another byte in front of every data byte of 24 or more.
pub struct MessageReader<'r, R> {
    rx: &'r mut R,
    hello: [u8; HELLO_LENGTH],
    /// The last bytes received
    recent: [u8; HELLO_LENGTH],
}

/// Including the length prefix
const HELLO_LENGTH: usize = 6;

impl<'r, R: Read> MessageReader<'r, R> {
    pub fn new(rx: &'r mut R) -> Self {
        let mut hello = [0; HELLO_LENGTH];
        let length = frame_message(&GeneralMessagesBuilder::new().hello(), &mut hello);
        assert_eq!(length, Ok(HELLO_LENGTH));
        Self {
            rx,
            hello,
            recent: [0; HELLO_LENGTH],
        }
    }

    /// Reads one message. Gives `ReceiveError::Hello` as soon as a whole `Hello` has arrived.
    pub async fn read<'b, M>(&mut self, buffer: &'b mut [u8]) -> Result<M, ReceiveError>
    where
        M: Decode<'b, ()>,
    {
        trace!("Reading framing length prefix");
        let mut length_bytes = [0u8; 2];
        self.read_bytes(&mut length_bytes).await?;
        let message_len = u16::from_be_bytes(length_bytes) as usize;

        let message = buffer
            .get_mut(..message_len)
            .ok_or(ReceiveError::MessageTooLarge)?;
        trace!("Reading {} bytes for the message", message_len);
        self.read_bytes(message).await?;

        trace!("Decoding message");
        minicbor::decode(message).map_err(|_| ReceiveError::DecodeError)
    }

    async fn read_bytes(&mut self, bytes: &mut [u8]) -> Result<(), ReceiveError> {
        for byte in bytes {
            self.rx
                .read_exact(core::slice::from_mut(byte))
                .await
                .map_err(|_| ReceiveError::ReadError)?;
            self.recent.rotate_left(1);
            self.recent[HELLO_LENGTH - 1] = *byte;
            if self.recent == self.hello {
                return Err(ReceiveError::Hello);
            }
        }
        Ok(())
    }
}

/// Send a CBOR message through the CDC-ACM sender with length-prefixed framing
///
/// Message format: [length_high_byte][length_low_byte][cbor_data...]
/// where length is the size of the CBOR data in bytes (big-endian u16)
pub async fn send_cbor_message<W: Write, M>(tx: &mut W, msg: &M) -> Result<(), SendError>
where
    M: minicbor::Encode<()> + minicbor::CborLen<()>,
{
    // Encode to a buffer first
    let mut buffer = [0u8; 4096];
    let encoded_len = minicbor::len(msg);
    minicbor::encode(msg, &mut buffer[..]).map_err(|_| SendError::EncodeError)?;

    if encoded_len > u16::MAX as usize {
        return Err(SendError::MessageTooLarge);
    }

    // Write length prefix (big-endian u16)
    let length_bytes = (encoded_len as u16).to_be_bytes();
    tx.write_all(&length_bytes)
        .await
        .map_err(|_| SendError::UsbError)?;

    // Write the encoded message
    tx.write_all(&buffer[..encoded_len])
        .await
        .map_err(|_| SendError::UsbError)
}
