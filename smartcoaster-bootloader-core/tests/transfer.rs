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

//! XFR: whole firmware transfers between the real download loop and the real host session.

mod common;

use common::{
    ACTIVE_SIZE, Coaster, CoasterResult, DFU_SIZE, HostResult, Sent, perfect_link, transfer,
    transfer_from,
};
use proptest::prelude::*;
use smartcoaster_messages::bootloader::CHUNK_SIZE;
use smartcoaster_messages::bootloader::builder::BootloaderMessagesBuilder;
use smartcoaster_messages::bootloader::chunk::ChunkResp;
use smartcoaster_messages::custom_data_types::{AsconHash256Bytes, VersionNumber};
use smartcoaster_messages::general::goodbye::GoodbyeReason::{
    self, DownloadHashMismatch, InstallingNewFirmware,
};
use smartcoaster_messages::{BootloaderMessages, decode_framed_message, frame_message};
use smartcoaster_shared_utils::bootloader_screens::BootloaderStatusMessage::{
    self, FirmwareInstalling, TransferringFirmware,
};
use smartcoaster_shared_utils::bootloader_screens::TransferProgress;
use smartcoaster_test_macros::req;

const OLD: &[u8] = b"old firmware";

/// An image in which neighbouring chunks differ.
fn image(length: usize) -> Vec<u8> {
    (0..length).map(|i| (i % 251) as u8).collect()
}

fn frame(message: &BootloaderMessages) -> Vec<u8> {
    let mut buffer = [0; 1024];
    let length = frame_message(message, &mut buffer).unwrap();
    buffer[..length].to_vec()
}

/// The chunk in a message from the host, if it is one.
fn chunk_in(message: &Sent) -> Option<ChunkResp> {
    let Sent::ByHost(bytes) = message else {
        return None;
    };
    match decode_framed_message(bytes) {
        Ok((_, BootloaderMessages::ChunkResp(chunk))) => Some(chunk),
        _ => None,
    }
}

/// The numbers of the chunks that the coaster asked for, in order.
fn requested(sent: &[Sent]) -> Vec<u32> {
    let requests = sent.iter().filter_map(|message| match message {
        Sent::ByCoaster(bytes) => match decode_framed_message(bytes) {
            Ok((_, BootloaderMessages::ChunkReq(request))) => Some(request.chunk_number),
            _ => None,
        },
        Sent::ByHost(_) => None,
    });
    requests.collect()
}

/// Whether the last message of the session was a goodbye from the coaster with this reason.
fn ended_with(sent: &[Sent], reason: GoodbyeReason) -> bool {
    let goodbye = BootloaderMessagesBuilder::new()
        .goodbye()
        .reason(reason)
        .build();
    sent.last() == Some(&Sent::ByCoaster(frame(&goodbye)))
}

fn progress(transferred_chunks: usize, total_chunks: usize) -> BootloaderStatusMessage {
    TransferringFirmware(TransferProgress {
        transferred_chunks,
        total_chunks,
    })
}

// Complete transfers

#[test]
#[req("BOOT-03", "BOOT-05")]
fn installs_images_of_any_size_that_fits() {
    for size in [
        1,
        CHUNK_SIZE - 1,
        CHUNK_SIZE,
        CHUNK_SIZE + 1,
        4096,
        4097,
        10_000,
        ACTIVE_SIZE,
    ] {
        let coaster = Coaster::running(OLD);
        let image = image(size);

        let result = transfer(&coaster, &image, perfect_link);

        assert_eq!(result.coaster, CoasterResult::Finished, "{size}");
        assert_eq!(result.host, HostResult::Finished, "{size}");
        assert!(ended_with(&result.sent, InstallingNewFirmware), "{size}");
        let chunks = size.div_ceil(CHUNK_SIZE) as u32;
        assert_eq!(requested(&result.sent), Vec::from_iter(0..chunks), "{size}");
        coaster.assert_starts(&image, &format!("after an image of {size} bytes"));
    }
}

#[test]
#[req("BOOT-02")]
fn shows_progress_after_each_chunk() {
    let result = transfer(&Coaster::running(OLD), &image(600), perfect_link);
    assert_eq!(
        result.shown,
        [
            progress(1, 3),
            progress(2, 3),
            progress(3, 3),
            FirmwareInstalling
        ]
    );
}

/// Released host tools rely on these bytes and on their order.
#[test]
#[req("BOOT-07")]
fn the_coaster_sends_the_same_bytes_as_released_bootloaders() {
    let result = transfer(&Coaster::running(OLD), &image(257), perfect_link);
    let by_coaster = result.sent.into_iter().filter_map(|message| match message {
        Sent::ByCoaster(bytes) => Some(bytes),
        Sent::ByHost(_) => None,
    });
    assert_eq!(
        by_coaster.collect::<Vec<_>>(),
        [
            // HelloResp: bootloader, version 0.0.0
            vec![0, 11, 0x82, 1, 0x81, 0x82, 0x82, 0, 0x80, 0x83, 0, 0, 0],
            // ReadyToDownloadResponse: chunks of 256 bytes
            vec![0, 7, 0x82, 1, 0x81, 0x81, 0x19, 0x01, 0x00],
            // ChunkReq: 0, then 1
            vec![0, 5, 0x82, 2, 0x81, 0x81, 0],
            vec![0, 5, 0x82, 2, 0x81, 0x81, 1],
            // Goodbye: installing
            vec![0, 7, 0x82, 4, 0x81, 0x81, 0x82, 0, 0x80],
        ]
    );
}

#[test]
#[req("BOOT-07")]
fn the_bootloader_and_the_image_give_their_versions() {
    let coaster = Coaster::running(OLD);
    let mut image = image(600);
    image[192..216].copy_from_slice(b"SmartCoaster ver\xEA\x07\x01\x00\x02\x00\x00\x00");
    let version = VersionNumber::new(0, 4, 1);
    let result = transfer_from(version, &coaster, &image, perfect_link);

    // HelloResp: bootloader, version 0.4.1
    let hello_resp = vec![0, 11, 0x82, 1, 0x81, 0x82, 0x82, 0, 0x80, 0x83, 0, 4, 1];
    assert_eq!(result.sent[1], Sent::ByCoaster(hello_resp));

    let Sent::ByHost(ready) = &result.sent[2] else {
        panic!("sent {:?}", result.sent[2]);
    };
    match decode_framed_message(ready) {
        Ok((_, BootloaderMessages::ReadyToDownload(ready))) => {
            assert_eq!(ready.version, VersionNumber::new(2026, 1, 2));
        }
        other => panic!("sent {other:?}"),
    }
    coaster.assert_starts(&image, "after the update");
}

// Whether the new firmware confirms that it started

#[test]
#[req("BOOT-06")]
fn firmware_that_does_not_confirm_is_replaced_by_the_old_one() {
    let coaster = Coaster::running(OLD);
    let image = image(10_000);
    transfer(&coaster, &image, perfect_link);

    assert!(coaster.start_without_confirming().starts_with(&image));

    coaster.assert_starts(OLD, "after new firmware did not confirm");
    coaster.assert_starts(OLD, "after the old firmware confirmed");

    transfer(&coaster, &image, perfect_link);
    coaster.assert_starts(&image, "after a second update");
}

#[test]
#[req("BOOT-06")]
fn firmware_that_confirmed_stays() {
    let coaster = Coaster::running(OLD);
    let image = image(10_000);
    transfer(&coaster, &image, perfect_link);
    coaster.assert_starts(&image, "after the update");

    for restart in 1..=3 {
        let running = coaster.start_without_confirming();
        assert!(running.starts_with(&image), "restart {restart}");
    }
}

// Damaged, lost, repeated and out-of-order chunks

#[test]
#[req("BOOT-04")]
fn asks_again_for_a_damaged_chunk() {
    let coaster = Coaster::running(OLD);
    let image = image(1000);
    let mut times_damaged = 0;

    let result = transfer(&coaster, &image, |message| match chunk_in(message) {
        Some(mut chunk) if chunk.chunk_number == 1 && times_damaged < 2 => {
            times_damaged += 1;
            chunk.chunk_data[100] ^= 1;
            vec![frame(&BootloaderMessages::ChunkResp(chunk))]
        }
        _ => perfect_link(message),
    });

    assert_eq!(requested(&result.sent), [0, 1, 1, 1, 2, 3]);
    assert_eq!(result.host, HostResult::Finished);
    coaster.assert_starts(&image, "after a damaged chunk");
}

/// Neither end has a time limit. USB itself sends lost packets again, so this is not expected in use.
#[test]
#[req("BOOT-05")]
fn a_lost_chunk_stops_the_transfer_and_keeps_the_old_firmware() {
    let coaster = Coaster::running(OLD);
    let result = transfer(&coaster, &image(1000), |message| match chunk_in(message) {
        Some(chunk) if chunk.chunk_number == 2 => vec![],
        _ => perfect_link(message),
    });

    assert_eq!(result.coaster, CoasterResult::Waiting);
    assert_eq!(result.host, HostResult::Waiting);
    coaster.assert_starts(OLD, "after a lost chunk");
}

#[test]
#[req("BOOT-04")]
fn a_repeated_chunk_is_used_once() {
    for repeated in 0..4 {
        let coaster = Coaster::running(OLD);
        let image = image(1000);
        let mut done = false;

        let result = transfer(&coaster, &image, |message| {
            let mut arriving = perfect_link(message);
            if !done && chunk_in(message).is_some_and(|c| c.chunk_number == repeated) {
                done = true;
                arriving.extend(perfect_link(message));
            }
            arriving
        });

        assert_eq!(result.coaster, CoasterResult::Finished, "{repeated}");
        assert_eq!(result.host, HostResult::Finished, "{repeated}");
        coaster.assert_starts(&image, &format!("after chunk {repeated} was repeated"));
    }
}

#[test]
#[req("BOOT-04")]
fn asks_again_when_another_chunk_arrives() {
    let coaster = Coaster::running(OLD);
    let image = image(1000);
    let mut chunks = Vec::new();

    // The third chunk asked for is replaced by an earlier one, then by a later one
    let result = transfer(&coaster, &image, |message| match chunk_in(message) {
        Some(chunk) => {
            chunks.push(perfect_link(message).concat());
            match chunks.len() {
                3 => vec![chunks[0].clone()],
                4 => {
                    let later = ChunkResp {
                        chunk_number: 3,
                        ..chunk
                    };
                    vec![frame(&BootloaderMessages::ChunkResp(later))]
                }
                _ => perfect_link(message),
            }
        }
        None => perfect_link(message),
    });

    assert_eq!(requested(&result.sent), [0, 1, 2, 2, 2, 3]);
    assert_eq!(result.host, HostResult::Finished);
    coaster.assert_starts(&image, "after chunks out of order");
}

// Images that must not be installed

#[test]
#[req("BOOT-05")]
fn an_image_with_the_wrong_hash_is_not_installed() {
    let coaster = Coaster::running(OLD);

    let result = transfer(&coaster, &image(1000), |message| match message {
        Sent::ByHost(bytes) => match decode_framed_message(bytes) {
            Ok((_, BootloaderMessages::ReadyToDownload(mut ready))) => {
                ready.hash = AsconHash256Bytes::from_bytes([0x55; 32]);
                vec![frame(&BootloaderMessages::ReadyToDownload(ready))]
            }
            _ => perfect_link(message),
        },
        Sent::ByCoaster(_) => perfect_link(message),
    });

    assert_eq!(result.coaster, CoasterResult::Finished);
    assert!(ended_with(&result.sent, DownloadHashMismatch));
    assert!(!result.shown.contains(&FirmwareInstalling));
    assert!(coaster.dfu_is_erased());
    coaster.assert_starts(OLD, "after a wrong hash");
}

/// The coaster finds out only when it has no room left (BOOT-10 is planned).
#[test]
#[req("BOOT-05")]
fn an_image_too_large_for_the_flash_is_not_installed() {
    let coaster = Coaster::running(OLD);

    let result = transfer(&coaster, &image(DFU_SIZE + 1), perfect_link);

    assert_eq!(
        result.coaster,
        CoasterResult::Reset("Failed to write to DFU partition: Flash(OutOfBounds)".into())
    );
    coaster.assert_starts(OLD, "after an image that is too large");
}

/// The incoming partition is one sector larger than the application's, so an image can fit one and not the other.
#[test]
#[req("BOOT-05")]
#[should_panic(expected = "issue #46:")]
fn an_image_too_large_for_the_application_is_not_installed() {
    let coaster = Coaster::running(OLD);

    let result = transfer(&coaster, &image(ACTIVE_SIZE + 1), perfect_link);

    assert!(
        !ended_with(&result.sent, InstallingNewFirmware),
        "issue #46: accepted an image larger than the application area"
    );
    coaster.assert_starts(OLD, "after an image larger than the application area");
}

// Broken connections

#[test]
#[req("BOOT-05")]
fn losing_the_link_at_any_message_leaves_a_working_coaster() {
    let image = image(1000);
    let messages = transfer(&Coaster::running(OLD), &image, perfect_link).sent;
    assert_eq!(messages.len(), 13);

    for lost_from in 0..messages.len() {
        let coaster = Coaster::running(OLD);
        let mut count = 0;
        let result = transfer(&coaster, &image, |message| {
            count += 1;
            if count > lost_from {
                vec![]
            } else {
                perfect_link(message)
            }
        });
        assert_eq!(result.host, HostResult::Waiting, "{lost_from}");

        // Only the last message, Goodbye, is sent after the image is accepted
        let accepted = lost_from == messages.len() - 1;
        let expected = if accepted { &image[..] } else { OLD };
        coaster.assert_starts(expected, &format!("after the link was lost at {lost_from}"));

        let second = transfer(&coaster, &image, perfect_link);
        assert_eq!(second.host, HostResult::Finished, "{lost_from}");
        coaster.assert_starts(&image, &format!("after a second try, {lost_from}"));
    }
}

proptest! {
    /// Only messages to the coaster are damaged. Damage in the other direction can reach issue #30 in the host session.
    #[test]
    #[req("BOOT-04", "BOOT-05")]
    fn a_noisy_link_never_installs_a_damaged_image(
        // The host sends four messages: Hello, ReadyToDownload and two chunks
        noise in prop::collection::vec((0..4usize, any::<prop::sample::Index>(), 0..8u8), 1..4),
    ) {
        let coaster = Coaster::running(OLD);
        let image = image(300);
        let mut sent_by_host = 0;

        let result = transfer(&coaster, &image, |message| {
            let mut arriving = perfect_link(message);
            if matches!(message, Sent::ByHost(_)) {
                for (_, byte, bit) in noise.iter().filter(|(number, ..)| *number == sent_by_host) {
                    let length = arriving[0].len();
                    arriving[0][byte.index(length)] ^= 1 << bit;
                }
                sent_by_host += 1;
            }
            arriving
        });

        prop_assert!(!matches!(result.coaster, CoasterResult::Reset(_)));
        let accepted = ended_with(&result.sent, InstallingNewFirmware);
        coaster.assert_starts(if accepted { &image } else { OLD }, "after noise");
    }
}
