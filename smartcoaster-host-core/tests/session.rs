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
//! UT-HOST: the computer's side of a firmware update.

use proptest::prelude::*;
use smartcoaster_host_core::{
    FrameError, Progress, SessionHandlerError, SmartcoasterHostFirmwareLoader,
};
use smartcoaster_messages::bootloader::CHUNK_SIZE;
use smartcoaster_messages::bootloader::builder::BootloaderMessagesBuilder;
use smartcoaster_messages::bootloader::chunk::ChunkResp;
use smartcoaster_messages::bootloader::ready_to_download::{
    ReadyToDownload, ReadyToDownloadResponse,
};
use smartcoaster_messages::custom_data_types::{AsconHash256Bytes, VersionNumber};
use smartcoaster_messages::general::builder::GeneralMessagesBuilder;
use smartcoaster_messages::general::goodbye::GoodbyeReason;
use smartcoaster_messages::general::hello::{HelloResp, SystemMode};
use smartcoaster_messages::protocol_schema::PROTOCOL_SCHEMA;
use smartcoaster_messages::{
    BootloaderMessages, GeneralMessages, decode_framed_message, frame_message,
};
use smartcoaster_test_macros::req;
use std::time::Duration;

const BUFFER_SIZE: usize = 4096;

type Loader = SmartcoasterHostFirmwareLoader<BUFFER_SIZE>;
type SessionResult = Result<Loader, SessionHandlerError>;

// Messages from the coaster, as bytes

fn general(message: GeneralMessages) -> Vec<u8> {
    let mut buffer = [0; 1024];
    let length = frame_message(&message, &mut buffer).unwrap();
    buffer[..length].to_vec()
}

fn bootloader(message: BootloaderMessages) -> Vec<u8> {
    let mut buffer = [0; 1024];
    let length = frame_message(&message, &mut buffer).unwrap();
    buffer[..length].to_vec()
}

fn hello_resp(mode: SystemMode) -> Vec<u8> {
    hello_resp_with(mode, VersionNumber::new(0, 4, 0))
}

fn hello_resp_with(mode: SystemMode, version: VersionNumber) -> Vec<u8> {
    general(
        GeneralMessagesBuilder::new()
            .hello_resp()
            .mode(mode)
            .version(version)
            .build(),
    )
}

fn ready_response(desired_chunk_size: u32) -> Vec<u8> {
    bootloader(BootloaderMessages::ReadyToDownloadResponse(
        ReadyToDownloadResponse { desired_chunk_size },
    ))
}

fn chunk_req(number: u32) -> Vec<u8> {
    bootloader(
        BootloaderMessagesBuilder::new()
            .chunk_req()
            .chunk_number(number)
            .build(),
    )
}

fn goodbye(reason: GoodbyeReason) -> Vec<u8> {
    bootloader(
        BootloaderMessagesBuilder::new()
            .goodbye()
            .reason(reason)
            .build(),
    )
}

/// Messages that only the computer sends.
fn messages_for_the_coaster() -> [Vec<u8>; 2] {
    [
        bootloader(
            BootloaderMessagesBuilder::new()
                .ready_to_download()
                .image_size_bytes(1)
                .version(VersionNumber::new(0, 0, 0))
                .hash(AsconHash256Bytes::default())
                .build(),
        ),
        bootloader(
            BootloaderMessagesBuilder::new()
                .chunk_resp()
                .chunk_number(0)
                .chunk_data([0; CHUNK_SIZE])
                .build(),
        ),
    ]
}

// Sessions in each state

/// An image in which neighbouring chunks differ.
fn image(length: usize) -> Vec<u8> {
    (0..length).map(|i| (i % 251) as u8).collect()
}

fn waiting_for_hello_resp(image: Vec<u8>) -> Loader {
    let mut session = Loader::session_handler(Loader::new(image), &[]).unwrap();
    assert_eq!(
        sent_general(&mut session),
        GeneralMessagesBuilder::new().hello()
    );
    session
}

fn waiting_for_ready_response(image: Vec<u8>) -> Loader {
    let session = waiting_for_hello_resp(image);
    let mut session =
        Loader::session_handler(session, &hello_resp(SystemMode::Bootloader)).unwrap();
    sent_ready_to_download(&mut session);
    session
}

fn transferring(image: Vec<u8>) -> Loader {
    let session = waiting_for_ready_response(image);
    Loader::session_handler(session, &ready_response(CHUNK_SIZE as u32)).unwrap()
}

fn error_of(result: SessionResult) -> Option<SessionHandlerError> {
    result.err()
}

// What the session wants to send

fn sent_general(session: &mut Loader) -> GeneralMessages {
    let bytes = Loader::get_bytes_to_send(session).expect("something to send");
    let (used, message) = decode_framed_message(bytes).unwrap();
    assert_eq!(used, bytes.len());
    message
}

fn sent_bootloader(session: &mut Loader) -> BootloaderMessages {
    let bytes = Loader::get_bytes_to_send(session).expect("something to send");
    let (used, message) = decode_framed_message(bytes).unwrap();
    assert_eq!(used, bytes.len());
    message
}

fn sent_ready_to_download(session: &mut Loader) -> ReadyToDownload {
    match sent_bootloader(session) {
        BootloaderMessages::ReadyToDownload(message) => message,
        other => panic!("sent {other:?}"),
    }
}

fn sent_chunk(session: &mut Loader) -> ChunkResp {
    match sent_bootloader(session) {
        BootloaderMessages::ChunkResp(message) => message,
        other => panic!("sent {other:?}"),
    }
}

fn request_chunk(session: Loader, number: u32) -> (Loader, ChunkResp) {
    let mut session = Loader::session_handler(session, &chunk_req(number)).unwrap();
    let chunk = sent_chunk(&mut session);
    (session, chunk)
}

// Start

#[test]
#[req("HOST-01")]
fn starts_by_sending_hello_once() {
    let mut session = Loader::new(image(10));
    assert_eq!(Loader::get_bytes_to_send(&mut session), None);

    let mut session = Loader::session_handler(session, &[]).unwrap();
    assert_eq!(
        sent_general(&mut session),
        GeneralMessagesBuilder::new().hello()
    );
    assert_eq!(Loader::get_bytes_to_send(&mut session), None);
    assert!(!Loader::is_session_ended(&session));
}

// Waiting for HelloResp

#[test]
#[req("BOOT-05", "HOST-01")]
fn announces_the_size_and_hash_of_the_image() {
    // Hashes of the bytes 0, 1, 2 and so on, published by the authors of Ascon:
    // https://github.com/ascon/ascon-c/blob/main/crypto_hash/asconhash256/LWC_HASH_KAT_128_256.txt
    let published = [
        (
            1,
            "0728621035AF3ED2BCA03BF6FDE900F9456F5330E4B5EE23E7F6A1E70291BC80",
        ),
        (
            33,
            "A58665A2CB9530C502096A7957A76E428AF4AD044B4DA5C471F9DA6F7B3E5868",
        ),
        (
            1024,
            "48140032BB7DF2E2B5C95D403C9AB69B4BC00453980BF85F15A84CAE2B09A0E9",
        ),
    ];
    for (size, hash) in published {
        let image = (0..size).map(|i| i as u8).collect();
        let hash = std::array::from_fn(|i| u8::from_str_radix(&hash[i * 2..][..2], 16).unwrap());

        let session = waiting_for_hello_resp(image);
        let mut session =
            Loader::session_handler(session, &hello_resp(SystemMode::Bootloader)).unwrap();
        let message = sent_ready_to_download(&mut session);

        assert_eq!(message.image_size_bytes, size);
        assert_eq!(message.hash, AsconHash256Bytes::from_bytes(hash), "{size}");
    }
}

#[test]
#[req("BOOT-07")]
fn sends_the_version_in_the_image() {
    let with_block = |block: &[u8; 28]| {
        let mut image = image(1000);
        image[192..220].copy_from_slice(block);
        image
    };
    let release = with_block(b"SmartCoaster ver\xEA\x07\x01\x00\x0C\x00\0\0\0\0\0\0");
    let development = with_block(b"SmartCoaster ver\x00\x00\x04\x00\xE7\x03dev\0\0\0");

    for (image, version) in [
        (release, VersionNumber::new(2026, 1, 12)),
        (
            development,
            VersionNumber::from_text("0.4.999-dev").unwrap(),
        ),
        (image(1000), VersionNumber::new(0, 0, 0)),
        (image(1), VersionNumber::new(0, 0, 0)),
    ] {
        let session = waiting_for_hello_resp(image);
        let mut session =
            Loader::session_handler(session, &hello_resp(SystemMode::Bootloader)).unwrap();
        assert_eq!(sent_ready_to_download(&mut session).version, version);
    }
}

/// Released bootloaders send 0.0.0.
#[test]
#[req("BOOT-07")]
fn accepts_every_bootloader_version() {
    for version in [
        VersionNumber::new(0, 0, 0),
        VersionNumber::new(0, 4, 0),
        VersionNumber::from_text("0.5.0-rc1").unwrap(),
        VersionNumber::new(u16::MAX, u16::MAX, u16::MAX),
    ] {
        let session = waiting_for_hello_resp(image(10));
        let response = hello_resp_with(SystemMode::Bootloader, version);
        let mut session = Loader::session_handler(session, &response).unwrap();
        assert_eq!(sent_ready_to_download(&mut session).image_size_bytes, 10);
    }
}

#[test]
fn refuses_a_coaster_that_is_not_in_update_mode() {
    let session = waiting_for_hello_resp(image(10));
    let result = Loader::session_handler(session, &hello_resp(SystemMode::Application));
    assert_eq!(
        error_of(result),
        Some(SessionHandlerError::IncorrectDeviceMode)
    );
}

/// They can be left over from an earlier session that was interrupted, and can start in the middle of a message.
#[test]
#[req("BOOT-12")]
fn skips_old_and_damaged_messages_before_the_hello_response() {
    let hello = general(GeneralMessagesBuilder::new().hello());
    let request = chunk_req(40);
    let answer = hello_resp(SystemMode::Bootloader);
    for old in [
        &[][..],
        &hello,
        &request,
        &request[2..],
        &answer[2..],
        &ready_response(256),
        &goodbye(GoodbyeReason::DownloadHashMismatch),
        &[0, 0],
        &[0, 1, 0xFF],
        &[0xFF; 100],
    ] {
        let mut session = Loader::session_handler(waiting_for_hello_resp(image(10)), old).unwrap();
        assert_eq!(Loader::get_bytes_to_send(&mut session), None, "{old:02x?}");

        let mut session = Loader::session_handler(session, &answer).unwrap();
        let ready = sent_ready_to_download(&mut session);
        assert_eq!(ready.image_size_bytes, 10, "{old:02x?}");
    }
}

// Waiting for ReadyToDownloadResponse

/// The coaster answers twice if an earlier session was interrupted after its Hello.
#[test]
#[req("BOOT-12")]
fn skips_a_second_hello_response() {
    let session = waiting_for_ready_response(image(1000));
    let arriving = [
        hello_resp(SystemMode::Bootloader),
        ready_response(256),
        chunk_req(0),
    ];
    let mut session = Loader::session_handler(session, &arriving.concat()).unwrap();
    assert_eq!(sent_chunk(&mut session).chunk_number, 0);
}

#[test]
#[req("BOOT-10")]
fn reports_that_the_coaster_refused_the_size() {
    let refused = goodbye(GoodbyeReason::ImageTooLarge);
    for state in [waiting_for_ready_response, transferring] {
        assert_eq!(
            error_of(Loader::session_handler(state(image(10)), &refused)),
            Some(SessionHandlerError::ImageTooLarge)
        );
    }
}

#[test]
fn waits_for_a_request_after_the_ready_response() {
    let mut session = transferring(image(1000));
    assert_eq!(Loader::get_bytes_to_send(&mut session), None);
    assert!(!Loader::is_session_ended(&session));
}

// Unexpected and damaged messages

#[test]
fn unexpected_messages_are_errors() {
    let [ready, chunk] = messages_for_the_coaster();
    let done = goodbye(GoodbyeReason::InstallingNewFirmware);
    for message in [&ready, &chunk, &chunk_req(0), &done] {
        let result = Loader::session_handler(waiting_for_ready_response(image(10)), message);
        assert_eq!(
            error_of(result),
            Some(SessionHandlerError::UnexpectedMessage),
            "{message:02x?} instead of a ready response"
        );
    }
    for message in [&ready, &chunk, &ready_response(256)] {
        let result = Loader::session_handler(transferring(image(10)), message);
        assert_eq!(
            error_of(result),
            Some(SessionHandlerError::UnexpectedMessage),
            "{message:02x?} during the transfer"
        );
    }
}

#[test]
fn damaged_messages_are_errors() {
    for state in [waiting_for_ready_response, transferring] {
        for damaged in [&[0, 0][..], &[0, 1, 0xFF], &[0, 4, 0x82, 0, 0x81, 0x61]] {
            let result = Loader::session_handler(state(image(10)), damaged);
            assert_eq!(
                error_of(result),
                Some(SessionHandlerError::FramingError(FrameError::DecodingError)),
                "{damaged:02x?}"
            );
        }
    }
}

fn hello_resp_with_schema(schema: Option<u16>) -> Vec<u8> {
    general(GeneralMessages::HelloResp(HelloResp {
        mode: SystemMode::Bootloader,
        version: VersionNumber::new(0, 6, 0),
        protocol_schema: schema,
    }))
}

fn sessions_with_schema(schema: Option<u16>) -> [Loader; 2] {
    [false, true].map(|transferring| {
        let session = waiting_for_hello_resp(image(10));
        let response = hello_resp_with_schema(schema);
        let mut session = Loader::session_handler(session, &response).unwrap();
        let ready = sent_ready_to_download(&mut session);
        assert_eq!(ready.protocol_schema, Some(PROTOCOL_SCHEMA));
        if transferring {
            session = Loader::session_handler(session, &ready_response(256)).unwrap();
        }
        session
    })
}

#[test]
#[req("BOOT-13")]
fn updates_a_coaster_with_any_schema_number() {
    for schema in [None, Some(1), Some(PROTOCOL_SCHEMA), Some(u16::MAX)] {
        let [_, session] = sessions_with_schema(schema);
        let (session, chunk) = request_chunk(session, 0);
        assert_eq!(chunk.chunk_data[..10], image(10));
        let done = goodbye(GoodbyeReason::InstallingNewFirmware);
        let session = Loader::session_handler(session, &done).unwrap();
        assert!(Loader::is_session_ended(&session), "{schema:?}");
    }
}

#[test]
#[req("HOST-08")]
fn blames_a_newer_coaster_for_messages_it_does_not_know() {
    // Goodbye with reason 255, message number 9, and a known message that does not belong here
    let new_reason = &[0, 8, 0x82, 4, 0x81, 0x81, 0x82, 0x18, 0xFF, 0x80][..];
    let new_message = &[0, 5, 0x82, 9, 0x81, 0x81, 0];
    let [out_of_place, _] = messages_for_the_coaster();
    let decoding = SessionHandlerError::FramingError(FrameError::DecodingError);
    for (message, usual) in [
        (new_reason, decoding),
        (new_message, decoding),
        (&out_of_place, SessionHandlerError::UnexpectedMessage),
    ] {
        for (schema, expected) in [
            (None, usual),
            (Some(1), usual),
            (Some(PROTOCOL_SCHEMA), usual),
            (
                Some(PROTOCOL_SCHEMA + 1),
                SessionHandlerError::CoasterIsNewer,
            ),
        ] {
            for session in sessions_with_schema(schema) {
                let error = error_of(Loader::session_handler(session, message));
                assert_eq!(error, Some(expected), "{schema:?}, {message:02x?}");
            }
        }
    }
}

/// Errors that the tool understands keep their own message.
#[test]
#[req("HOST-08", "HOST-04")]
fn a_newer_coaster_can_reject_an_image() {
    let [_, session] = sessions_with_schema(Some(PROTOCOL_SCHEMA + 1));
    let result = Loader::session_handler(session, &goodbye(GoodbyeReason::DownloadHashMismatch));
    assert_eq!(error_of(result), Some(SessionHandlerError::ImageRejected));
}

// Chunks

#[test]
#[req("BOOT-04", "HOST-01")]
fn sends_the_requested_chunk() {
    let image = image(1000);
    let (_, chunk) = request_chunk(transferring(image.clone()), 2);

    assert_eq!(chunk.chunk_number, 2);
    assert_eq!(chunk.chunk_data[..], image[512..768]);
    assert!(chunk.is_crc_ok());
}

#[test]
#[req("BOOT-04")]
fn pads_the_last_chunk_with_zeros() {
    let image = image(1000);
    let (_, chunk) = request_chunk(transferring(image.clone()), 3);

    assert_eq!(chunk.chunk_data[..232], image[768..]);
    assert_eq!(chunk.chunk_data[232..], [0; 24]);
    assert!(chunk.is_crc_ok());
}

#[test]
#[req("BOOT-04")]
fn sends_a_chunk_again_when_asked() {
    let (session, first) = request_chunk(transferring(image(1000)), 1);
    let (session, second) = request_chunk(session, 1);
    assert_eq!(first, second);

    // The transfer carries on afterwards
    assert_eq!(request_chunk(session, 2).1.chunk_number, 2);
}

#[test]
fn refuses_a_chunk_past_the_end() {
    for (size, first_missing) in [(1, 1), (256, 1), (257, 2), (1000, 4)] {
        for number in [first_missing, first_missing + 1, u32::MAX] {
            let result = Loader::session_handler(transferring(image(size)), &chunk_req(number));
            assert_eq!(
                error_of(result),
                Some(SessionHandlerError::ChunkRequestOutOfBounds),
                "chunk {number} of {size} bytes"
            );
        }
    }
}

#[test]
fn uses_a_smaller_chunk_size_when_asked() {
    let image = image(1000);
    let session = waiting_for_ready_response(image.clone());
    let session = Loader::session_handler(session, &ready_response(64)).unwrap();
    let (_, chunk) = request_chunk(session, 3);

    assert_eq!(chunk.chunk_data[..64], image[192..256]);
    assert_eq!(chunk.chunk_data[64..], [0; 192]);
}

#[test]
#[req("HOST-01")]
fn refuses_an_impossible_chunk_size() {
    for size in [0, CHUNK_SIZE as u32 + 1, u32::MAX] {
        let session = waiting_for_ready_response(image(1000));
        assert_eq!(
            error_of(Loader::session_handler(session, &ready_response(size))),
            Some(SessionHandlerError::UnsupportedChunkSize(size))
        );
    }
}

#[test]
#[req("HOST-01")]
fn accepts_the_smallest_and_largest_chunk_sizes() {
    let image = image(1000);
    for size in [1, CHUNK_SIZE] {
        let session = waiting_for_ready_response(image.clone());
        let session = Loader::session_handler(session, &ready_response(size as u32)).unwrap();
        let (_, chunk) = request_chunk(session, 3);
        let end = image.len().min(4 * size);
        assert_eq!(chunk.chunk_data[..end - 3 * size], image[3 * size..end]);
    }
}

/// The error comes before Hello, so the coaster is still ready for the right file.
#[test]
#[req("HOST-01")]
fn refuses_an_empty_image_before_sending_anything() {
    assert_eq!(
        error_of(Loader::session_handler(Loader::new(Vec::new()), &[])),
        Some(SessionHandlerError::EmptyImage)
    );
}

/// The coaster has 2 MB for the application.
#[test]
#[req("HOST-06")]
fn refuses_an_image_that_is_too_large_before_sending_anything() {
    let largest = 2 * 1024 * 1024;
    assert_eq!(
        error_of(Loader::session_handler(
            Loader::new(vec![0; largest + 1]),
            &[]
        )),
        Some(SessionHandlerError::ImageTooLarge)
    );
    waiting_for_hello_resp(vec![0; largest]);
}

// Time limits

#[test]
#[req("HOST-07")]
fn allows_a_longer_silence_only_after_the_last_chunk() {
    let usual = Duration::from_secs(10);
    let limit = |session: &Loader| Loader::silence_limit(session);
    assert_eq!(limit(&waiting_for_hello_resp(image(600))), usual);
    assert_eq!(limit(&waiting_for_ready_response(image(600))), usual);

    let mut session = transferring(image(600));
    assert_eq!(limit(&session), usual);
    for (chunk, expected) in [(0, usual), (1, usual), (2, Duration::from_secs(120))] {
        session = request_chunk(session, chunk).0;
        assert_eq!(limit(&session), expected, "after chunk {chunk}");
    }
}

// Progress

#[test]
#[req("HOST-01")]
fn progress_counts_the_chunks_sent() {
    let session = waiting_for_ready_response(image(1000));
    let progress = |max_chunks, current_chunk| Progress {
        max_chunks,
        current_chunk,
    };
    assert_eq!(Loader::get_chunk_progress(&session), progress(0, 0));

    let mut session = Loader::session_handler(session, &ready_response(256)).unwrap();
    assert_eq!(Loader::get_chunk_progress(&session), progress(4, 0));
    for number in 0..4 {
        session = request_chunk(session, number).0;
        assert_eq!(
            Loader::get_chunk_progress(&session),
            progress(4, number + 1)
        );
    }
    // Sent again
    session = request_chunk(session, 3).0;
    assert_eq!(Loader::get_chunk_progress(&session), progress(4, 4));
}

fn total_chunks(image_size: usize) -> u32 {
    Loader::get_chunk_progress(&transferring(image(image_size))).max_chunks
}

#[test]
#[req("HOST-01")]
fn progress_total_is_the_number_of_chunks() {
    for (size, chunks) in [
        (1, 1),
        (2, 1),
        (255, 1),
        (256, 1),
        (257, 2),
        (258, 2),
        (512, 2),
        (513, 3),
        (1000, 4),
    ] {
        assert_eq!(total_chunks(size), chunks, "{size} bytes");
    }
}

// The end of the session

#[test]
#[req("HOST-04")]
fn ends_when_the_coaster_accepts_the_image() {
    let (session, _) = request_chunk(transferring(image(10)), 0);
    let accepted = goodbye(GoodbyeReason::InstallingNewFirmware);
    let mut session = Loader::session_handler(session, &accepted).unwrap();

    assert!(Loader::is_session_ended(&session));
    assert_eq!(Loader::get_bytes_to_send(&mut session), None);
    assert_eq!(
        error_of(Loader::session_handler(session, &[])),
        Some(SessionHandlerError::SessionEnded)
    );
}

#[test]
#[req("HOST-04")]
fn a_rejected_image_is_an_error() {
    let (session, _) = request_chunk(transferring(image(10)), 0);
    let rejected = goodbye(GoodbyeReason::DownloadHashMismatch);
    assert_eq!(
        error_of(Loader::session_handler(session, &rejected)),
        Some(SessionHandlerError::ImageRejected)
    );
}

// How the bytes arrive

/// Plays the coaster's part of a whole transfer. `deliver` passes its messages to the session.
fn transfer(image: &[u8], deliver: impl Fn(Loader, &[u8]) -> SessionResult) -> Vec<u8> {
    let session = waiting_for_hello_resp(image.to_vec());
    let mut session = deliver(session, &hello_resp(SystemMode::Bootloader)).unwrap();
    let size = sent_ready_to_download(&mut session).image_size_bytes as usize;

    // The bootloader sends these two without waiting in between
    let first = [ready_response(256), chunk_req(0)].concat();
    session = deliver(session, &first).unwrap();

    let mut received = Vec::new();
    loop {
        let chunk = sent_chunk(&mut session);
        assert!(chunk.is_crc_ok());
        assert_eq!(chunk.chunk_number as usize, received.len() / CHUNK_SIZE);
        received.extend(chunk.chunk_data);
        if received.len() >= size {
            break;
        }
        session = deliver(session, &chunk_req(chunk.chunk_number + 1)).unwrap();
    }
    received.truncate(size);

    let accepted = goodbye(GoodbyeReason::InstallingNewFirmware);
    assert!(Loader::is_session_ended(
        &deliver(session, &accepted).unwrap()
    ));
    received
}

#[test]
#[req("HOST-01")]
fn transfers_whole_images() {
    for size in [1, 255, 256, 257, 1000, 70_000] {
        let image = image(size);
        let received = transfer(&image, Loader::session_handler);
        assert!(received == image, "{size} bytes");
    }
}

#[test]
#[req("HOST-01")]
fn accepts_messages_in_pieces() {
    let image = image(1000);
    let received = transfer(&image, |mut session, bytes| {
        for (i, byte) in bytes.iter().enumerate() {
            if i > 0 {
                assert_eq!(Loader::get_bytes_to_send(&mut session), None);
            }
            session = Loader::session_handler(session, &[*byte])?;
        }
        Ok(session)
    });
    assert!(received == image);
}

#[test]
fn refuses_more_bytes_than_the_buffer_holds() {
    // A length of 65,535 is never complete
    let session = waiting_for_hello_resp(image(10));
    let mut session = Loader::session_handler(session, &[0xFF; BUFFER_SIZE]).unwrap();
    assert_eq!(Loader::get_bytes_to_send(&mut session), None);
    assert_eq!(
        error_of(Loader::session_handler(session, &[0xFF])),
        Some(SessionHandlerError::RxBufferNotEnoughSpace)
    );
}

#[test]
fn a_message_too_large_to_send_is_an_error() {
    let session = SmartcoasterHostFirmwareLoader::<5>::new(image(10));
    let result = SmartcoasterHostFirmwareLoader::session_handler(session, &[]);
    assert_eq!(
        result.err(),
        Some(SessionHandlerError::FramingError(
            FrameError::BufferTooSmall(6)
        ))
    );
}

// Property tests

proptest! {
    #[test]
    #[req("HOST-01")]
    fn transfers_any_image(image in prop::collection::vec(any::<u8>(), 1..2000)) {
        prop_assert_eq!(transfer(&image, Loader::session_handler), image);
    }

    #[test]
    #[req("HOST-01")]
    fn progress_reaches_the_total_for_any_image(size in 1..2000usize, chunk_size in 1..=CHUNK_SIZE) {
        let session = waiting_for_ready_response(image(size));
        let ready = ready_response(chunk_size as u32);
        let mut session = Loader::session_handler(session, &ready).unwrap();

        // Asks for chunks until all bytes have been sent
        let mut chunks = 0;
        while chunks * chunk_size < size {
            session = request_chunk(session, chunks as u32).0;
            chunks += 1;
        }
        let chunks = chunks as u32;
        let done = Progress { max_chunks: chunks, current_chunk: chunks };
        prop_assert_eq!(Loader::get_chunk_progress(&session), done);
    }

    /// The bytes form a complete message, so that they are nearly always decoded.
    #[test]
    fn random_messages_never_panic(message in prop::collection::vec(any::<u8>(), 0..600)) {
        let mut framed = (message.len() as u16).to_be_bytes().to_vec();
        framed.extend(message);
        for state in [waiting_for_hello_resp, waiting_for_ready_response, transferring] {
            let _ = Loader::session_handler(state(image(1000)), &framed);
        }
    }

    #[test]
    fn random_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..5000)) {
        for state in [waiting_for_hello_resp, waiting_for_ready_response, transferring] {
            let _ = Loader::session_handler(state(image(1000)), &bytes);
        }
    }

    #[test]
    fn a_damaged_message_never_panics(
        number in any::<u32>(),
        position in any::<prop::sample::Index>(),
        value in any::<u8>(),
    ) {
        let damage = |mut message: Vec<u8>| {
            let position = position.index(message.len());
            message[position] = value;
            message
        };
        let hello_resp = damage(hello_resp(SystemMode::Bootloader));
        let _ = Loader::session_handler(waiting_for_hello_resp(image(1000)), &hello_resp);
        let _ = Loader::session_handler(transferring(image(1000)), &damage(chunk_req(number)));

        // The chunk size is used when a chunk is asked for
        let ready = damage(ready_response(CHUNK_SIZE as u32));
        if let Ok(session) = Loader::session_handler(waiting_for_ready_response(image(1000)), &ready) {
            let _ = Loader::session_handler(session, &chunk_req(0));
        }
    }
}
