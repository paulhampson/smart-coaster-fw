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

use crate::cbor_send_receive::{MessageReader, ReceiveError, send_cbor_message};
use crate::logging::{Debug2Format, debug, error, info, trace, warn};
use ascon_hash::{AsconHash256, Digest};
use core::cmp::min;
use embassy_boot::{BlockingFirmwareUpdater, FirmwareUpdaterConfig};
use embedded_io_async::{Read, Write};
use embedded_storage::nor_flash::NorFlash;
use smartcoaster_messages::bootloader::CHUNK_SIZE;
use smartcoaster_messages::bootloader::builder::BootloaderMessagesBuilder;
use smartcoaster_messages::custom_data_types::AsconHash256Bytes;
pub use smartcoaster_messages::custom_data_types::VersionNumber;
use smartcoaster_messages::general::builder::GeneralMessagesBuilder;
use smartcoaster_messages::general::goodbye::GoodbyeReason;
use smartcoaster_messages::general::hello::SystemMode::Bootloader;
pub use smartcoaster_messages::image_version;
use smartcoaster_messages::protocol_schema::{PROTOCOL_SCHEMA, schema_of};
use smartcoaster_messages::{BootloaderMessages, GeneralMessages};
use smartcoaster_shared_utils::bootloader_screens::{BootloaderStatusMessage, TransferProgress};

/// How a session with the host ended.
enum SessionEnd {
    /// The whole image was received, and was accepted or rejected.
    Finished,
    /// The image is too large, so nothing was received.
    Refused,
    /// The host sent another `Hello`.
    HostStartedAgain,
}

/// Receives new firmware into the DFU partition, and marks it for installation if its hash is right.
///
/// The host can start again at any time with another `Hello`. An image of more than `max_image_size` bytes is refused,
/// and the host can then start again with another one.
///
/// `aligned` is for the updater, which needs `STATE::WRITE_SIZE` bytes. `version` is the bootloader's own, for the host.
/// `show_status` is given what the display should show. Panics if it cannot send or cannot use the flash.
pub async fn firmware_download<W: Write, R: Read, DFU: NorFlash, STATE: NorFlash>(
    sender: &mut W,
    receiver: &mut R,
    mut flash: FirmwareUpdaterConfig<DFU, STATE>,
    aligned: &mut [u8],
    max_image_size: usize,
    version: VersionNumber,
    show_status: impl Fn(BootloaderStatusMessage),
) {
    let mut reader = MessageReader::new(receiver);
    let mut buffer = [0u8; 1024];

    wait_for_hello(&mut reader, &mut buffer).await;
    loop {
        let hello_resp = GeneralMessagesBuilder::new()
            .hello_resp()
            .mode(Bootloader)
            .version(version)
            .protocol_schema(PROTOCOL_SCHEMA)
            .build();
        send_cbor_message(sender, &hello_resp)
            .await
            .expect("Failed to send HelloResp");

        // An updater does not erase the sector that it erased last, so each session needs a new one
        let config = FirmwareUpdaterConfig {
            dfu: &mut flash.dfu,
            state: &mut flash.state,
        };
        let mut updater = BlockingFirmwareUpdater::new(config, aligned);

        match receive_image(
            sender,
            &mut reader,
            &mut buffer,
            &mut updater,
            max_image_size,
            &show_status,
        )
        .await
        {
            SessionEnd::Finished => return,
            SessionEnd::Refused => wait_for_hello(&mut reader, &mut buffer).await,
            SessionEnd::HostStartedAgain => {
                info!("The host started again");
                show_status(BootloaderStatusMessage::WaitingForFirmware);
            }
        }
    }
}

async fn wait_for_hello<R: Read>(reader: &mut MessageReader<'_, R>, buffer: &mut [u8]) {
    info!("Waiting for Hello message");
    loop {
        match reader.read(buffer).await {
            Ok(GeneralMessages::Hello(_)) | Err(ReceiveError::Hello) => return,
            Ok(message) => debug!("Received message: {:?}", Debug2Format(&message)),
            Err(e) => warn!("Failed to read message: {:?}", Debug2Format(&e)),
        }
    }
}

/// Holds the part of a session that follows `HelloResp`.
async fn receive_image<W: Write, R: Read, DFU: NorFlash, STATE: NorFlash>(
    sender: &mut W,
    reader: &mut MessageReader<'_, R>,
    buffer: &mut [u8],
    updater: &mut BlockingFirmwareUpdater<'_, DFU, STATE>,
    max_image_size: usize,
    show_status: &impl Fn(BootloaderStatusMessage),
) -> SessionEnd {
    info!("Waiting for ReadyToDownload message");
    let ready_to_download = loop {
        match reader.read(buffer).await {
            Ok(BootloaderMessages::ReadyToDownload(ready_to_download)) => break ready_to_download,
            Ok(message) => debug!("Received message: {:?}", Debug2Format(&message)),
            Err(ReceiveError::Hello) => return SessionEnd::HostStartedAgain,
            Err(e) => warn!("Failed to read message: {:?}", Debug2Format(&e)),
        }
    };
    let image_size = ready_to_download.image_size_bytes as usize;
    let expected_image_hash = ready_to_download.hash;
    info!(
        "Update protocol: host {}, this bootloader {}",
        schema_of(ready_to_download.protocol_schema),
        PROTOCOL_SCHEMA
    );
    info!("Image size: {} bytes", image_size);
    info!("Image hash: {:?}", Debug2Format(&expected_image_hash));

    if image_size > max_image_size {
        error!(
            "Image is too large - there is room for {} bytes",
            max_image_size
        );
        send_goodbye(sender, GoodbyeReason::ImageTooLarge).await;
        return SessionEnd::Refused;
    }

    let resp = BootloaderMessagesBuilder::new()
        .ready_to_download_response()
        .build();
    send_cbor_message(sender, &resp)
        .await
        .expect("Failed to send ReadyToDownloadResponse");

    let mut received_image_hash = AsconHash256::new();
    let mut chunk_index = 0;
    request_chunk(sender, chunk_index).await;

    loop {
        info!("Waiting for ChunkResp message");
        let chunk_resp = match reader.read(buffer).await {
            Ok(BootloaderMessages::ChunkResp(chunk_resp)) => chunk_resp,
            Ok(message) => {
                debug!("Received message: {:?}", Debug2Format(&message));
                continue;
            }
            Err(ReceiveError::Hello) => return SessionEnd::HostStartedAgain,
            Err(e) => {
                warn!("Failed to read message: {:?}", Debug2Format(&e));
                continue;
            }
        };

        if chunk_resp.chunk_number != chunk_index {
            warn!(
                "Got chunk number {} but expected {}",
                chunk_resp.chunk_number, chunk_index
            );
        } else if !chunk_resp.is_crc_ok() {
            warn!("CRC failed on chunk {}", chunk_index);
        } else {
            trace!("Chunk {} CRC OK", chunk_index);
            show_status(BootloaderStatusMessage::TransferringFirmware(
                TransferProgress {
                    transferred_chunks: chunk_index as usize + 1,
                    total_chunks: image_size.div_ceil(CHUNK_SIZE),
                },
            ));

            let offset = chunk_index as usize * CHUNK_SIZE;
            let valid_chunk_data_length = min(CHUNK_SIZE, image_size - offset);
            let data = &chunk_resp.chunk_data[..valid_chunk_data_length];
            info!("Valid chunk data length: {}", valid_chunk_data_length);
            received_image_hash.update(data);
            updater
                .write_firmware(offset, data)
                .expect("Failed to write to DFU partition");

            chunk_index += 1;
            if chunk_index as usize * CHUNK_SIZE >= image_size {
                break;
            }
        }
        // The next chunk, or the same one again if it did not arrive correctly
        request_chunk(sender, chunk_index).await;
    }

    info!("Download finished");
    let received_hash = AsconHash256Bytes::from_bytes(received_image_hash.finalize().into());
    let goodbye_reason = if expected_image_hash == received_hash {
        info!("Image hash matches - will swap to new firmware version");
        show_status(BootloaderStatusMessage::FirmwareInstalling);
        updater
            .mark_updated()
            .expect("Unable to mark update available");
        GoodbyeReason::InstallingNewFirmware
    } else {
        error!("Image hash does not match - system will boot into existing software version");
        // this will clear the DFU partition area
        updater
            .prepare_update()
            .expect("Unable to clear DFU partition");
        // this puts the bootloader into a state that says the existing firmware is OK to boot
        updater
            .mark_booted()
            .expect("Unable to mark existing firmware as OK");
        GoodbyeReason::DownloadHashMismatch
    };
    send_goodbye(sender, goodbye_reason).await;
    SessionEnd::Finished
}

async fn request_chunk<W: Write>(sender: &mut W, chunk_number: u32) {
    let request = BootloaderMessagesBuilder::new()
        .chunk_req()
        .chunk_number(chunk_number)
        .build();
    send_cbor_message(sender, &request)
        .await
        .expect("Failed to send ChunkReq");
}

async fn send_goodbye<W: Write>(sender: &mut W, reason: GoodbyeReason) {
    info!("Sending goodbye - reason: {:?}", Debug2Format(&reason));
    let goodbye = BootloaderMessagesBuilder::new()
        .goodbye()
        .reason(reason)
        .build();
    send_cbor_message(sender, &goodbye)
        .await
        .expect("Failed to send Goodbye");
}
