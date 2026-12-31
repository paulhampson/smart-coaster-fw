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
//! UT-MSG: the messages exchanged with the bootloader.

use proptest::prelude::*;
use smartcoaster_messages::bootloader::CHUNK_SIZE;
use smartcoaster_messages::bootloader::builder::BootloaderMessagesBuilder;
use smartcoaster_messages::bootloader::chunk::ChunkResp;
use smartcoaster_messages::custom_data_types::{AsconHash256Bytes, VersionNumber};
use smartcoaster_messages::general::builder::GeneralMessagesBuilder;
use smartcoaster_messages::general::goodbye::GoodbyeReason;
use smartcoaster_messages::general::hello::SystemMode;
use smartcoaster_messages::protocol_schema::{PROTOCOL_SCHEMA, schema_of};
use smartcoaster_messages::{
    ApplicationMessages, BootloaderMessages, FrameError, GeneralMessages, decode_framed_message,
    frame_message,
};
use smartcoaster_test_macros::req;
use std::fmt::Debug;

/// The receive buffer in released bootloaders.
const DEVICE_BUFFER_SIZE: usize = 1024;

trait Message: minicbor::Encode<()> + minicbor::CborLen<()> + Debug + PartialEq {}
impl<M: minicbor::Encode<()> + minicbor::CborLen<()> + Debug + PartialEq> Message for M {}

fn frame<M: Message>(message: &M) -> Vec<u8> {
    let mut buffer = [0; 2048];
    let length = frame_message(message, &mut buffer).unwrap();
    buffer[..length].to_vec()
}

/// Checks both directions, because the coaster and the computer each do one of them.
fn assert_wire_format<M>(message: M, expected: &[u8])
where
    M: Message + for<'b> minicbor::Decode<'b, ()>,
{
    assert_eq!(frame(&message), expected);
    assert_eq!(
        decode_framed_message(expected),
        Ok((expected.len(), message))
    );
}

fn hello() -> GeneralMessages {
    GeneralMessagesBuilder::new().hello()
}

fn hello_resp(mode: SystemMode, version: VersionNumber) -> GeneralMessages {
    GeneralMessagesBuilder::new()
        .hello_resp()
        .mode(mode)
        .version(version)
        .build()
}

fn ready_to_download(size: u32, version: VersionNumber, hash: [u8; 32]) -> BootloaderMessages {
    BootloaderMessagesBuilder::new()
        .ready_to_download()
        .image_size_bytes(size)
        .version(version)
        .hash(AsconHash256Bytes::from_bytes(hash))
        .build()
}

fn chunk_req(number: u32) -> BootloaderMessages {
    BootloaderMessagesBuilder::new()
        .chunk_req()
        .chunk_number(number)
        .build()
}

fn chunk_resp(number: u32, data: [u8; CHUNK_SIZE]) -> BootloaderMessages {
    BootloaderMessagesBuilder::new()
        .chunk_resp()
        .chunk_number(number)
        .chunk_data(data)
        .build()
}

fn goodbye(reason: GoodbyeReason) -> BootloaderMessages {
    BootloaderMessagesBuilder::new()
        .goodbye()
        .reason(reason)
        .build()
}

/// The bytes 0, 1, 2 and so on, as chunk data.
fn counting_data() -> [u8; CHUNK_SIZE] {
    std::array::from_fn(|i| i as u8)
}

// Wire format. Coasters in use keep their old bootloader, so these bytes must not change.

#[test]
#[req("BOOT-07")]
fn hello_wire_format() {
    assert_wire_format(hello(), &[0, 4, 0x82, 0, 0x81, 0x80]);
}

#[test]
#[req("BOOT-07")]
fn hello_resp_wire_format() {
    assert_wire_format(
        hello_resp(SystemMode::Bootloader, VersionNumber::new(1, 2, 3)),
        &[0, 11, 0x82, 1, 0x81, 0x82, 0x82, 0, 0x80, 0x83, 1, 2, 3],
    );
    assert_wire_format(
        hello_resp(SystemMode::Application, VersionNumber::new(2026, 24, 0)),
        &[
            0, 14, 0x82, 1, 0x81, 0x82, 0x82, 1, 0x80, 0x83, 0x19, 0x07, 0xEA, 0x18, 24, 0,
        ],
    );
}

#[test]
#[req("BOOT-07")]
fn version_suffix_wire_format() {
    let development = VersionNumber::from_text("2026.1.999-dev").unwrap();
    let mut version = vec![0x84, 0x19, 0x07, 0xEA, 1, 0x19, 0x03, 0xE7];
    version.extend([0x63, b'd', b'e', b'v']);

    let mut expected = vec![0, 19, 0x82, 1, 0x81, 0x82, 0x82, 0, 0x80];
    expected.extend(&version);
    assert_wire_format(hello_resp(SystemMode::Bootloader, development), &expected);

    let mut expected = vec![0, 52, 0x82, 0, 0x81, 0x83, 1];
    expected.extend(&version);
    expected.extend([0x81, 0x98, 32]);
    expected.extend([0; 32]);
    assert_wire_format(ready_to_download(1, development, [0; 32]), &expected);
}

#[test]
#[req("BOOT-13")]
fn protocol_schema_wire_format() {
    let hello_resp = |schema| {
        GeneralMessagesBuilder::new()
            .hello_resp()
            .mode(SystemMode::Bootloader)
            .version(VersionNumber::new(1, 2, 3))
            .protocol_schema(schema)
            .build()
    };
    let start = [0x82, 1, 0x81, 0x83, 0x82, 0, 0x80, 0x83, 1, 2, 3];
    assert_wire_format(hello_resp(2), &[&[0, 12][..], &start, &[2]].concat());
    // The longest number
    assert_wire_format(
        hello_resp(u16::MAX),
        &[&[0, 14][..], &start, &[0x19, 0xFF, 0xFF]].concat(),
    );

    let ready = BootloaderMessagesBuilder::new()
        .ready_to_download()
        .image_size_bytes(1)
        .version(VersionNumber::new(1, 2, 3))
        .hash(AsconHash256Bytes::from_bytes([0; 32]))
        .protocol_schema(2)
        .build();
    let mut expected = vec![0, 45, 0x82, 0, 0x81, 0x84, 1, 0x83, 1, 2, 3, 0x81, 0x98, 32];
    expected.extend([0; 32]);
    expected.push(2);
    assert_wire_format(ready, &expected);
}

/// Released bootloaders and host tools send no number.
#[test]
#[req("BOOT-13")]
fn a_missing_schema_number_means_the_released_protocol() {
    assert_eq!(schema_of(None), 1);
    assert_eq!(schema_of(Some(1)), 1);
    assert_eq!(schema_of(Some(PROTOCOL_SCHEMA)), 2);
}

/// The version in the messages of releases v0.3.0 to v2026.1.0. Do not change it.
#[derive(Debug, PartialEq, minicbor::Encode, minicbor::Decode)]
struct ReleasedVersion {
    #[n(0)]
    major: u16,
    #[n(1)]
    minor: u16,
    #[n(2)]
    patch: u16,
}

#[derive(Debug, PartialEq, minicbor::Encode, minicbor::Decode)]
struct ReleasedReadyToDownload {
    #[n(0)]
    image_size_bytes: u32,
    #[n(1)]
    version: ReleasedVersion,
    #[n(2)]
    hash: ReleasedHash,
}

#[derive(Debug, PartialEq, minicbor::Encode, minicbor::Decode)]
struct ReleasedHash {
    #[n(0)]
    hash: [u8; 32],
}

#[derive(Debug, PartialEq, minicbor::Encode, minicbor::Decode)]
enum ReleasedBootloaderMessages {
    #[n(0)]
    ReadyToDownload(#[n(0)] ReleasedReadyToDownload),
}

/// Coasters in use keep their released bootloader, which must be able to read the version of new firmware.
#[test]
#[req("BOOT-07")]
fn released_bootloaders_read_a_version_with_a_suffix() {
    for text in ["2026.1.999-dev", "2026.1.999-alpha", "2026.1.999"] {
        let version = VersionNumber::from_text(text).unwrap();
        let framed = frame(&ready_to_download(300, version, [7; 32]));
        let expected = ReleasedBootloaderMessages::ReadyToDownload(ReleasedReadyToDownload {
            image_size_bytes: 300,
            version: ReleasedVersion {
                major: 2026,
                minor: 1,
                patch: 999,
            },
            hash: ReleasedHash { hash: [7; 32] },
        });
        let read: ReleasedBootloaderMessages = minicbor::decode(&framed[2..]).unwrap();
        assert_eq!(read, expected, "{text}");
    }
}

#[test]
#[req("BOOT-07")]
fn refuses_a_suffix_that_is_too_long() {
    let mut framed = frame(&hello_resp(
        SystemMode::Bootloader,
        VersionNumber::from_text("1.2.3-alpha").unwrap(),
    ));
    let length = framed.len();
    framed[1] += 1;
    framed[length - 6] += 1; // The length of the text
    framed.push(b'x');
    assert_eq!(
        decode_framed_message::<GeneralMessages>(&framed),
        Err(FrameError::DecodingError)
    );
}

#[test]
#[req("BOOT-05", "BOOT-07")]
fn ready_to_download_wire_format() {
    let mut expected = vec![0, 56, 0x82, 0, 0x81, 0x83];
    expected.extend([0x1A, 0x00, 0x03, 0x35, 0x40]); // 210,240 bytes
    expected.extend([0x83, 1, 2, 3]);
    expected.extend([0x81, 0x98, 32]);
    let hash = std::array::from_fn(|i| i as u8);
    expected.extend(0..24);
    expected.extend((24..32).flat_map(|byte| [0x18, byte]));

    assert_wire_format(
        ready_to_download(210_240, VersionNumber::new(1, 2, 3), hash),
        &expected,
    );
}

#[test]
fn ready_to_download_response_wire_format() {
    assert_wire_format(
        BootloaderMessagesBuilder::new()
            .ready_to_download_response()
            .build(),
        &[0, 7, 0x82, 1, 0x81, 0x81, 0x19, 0x01, 0x00],
    );
}

#[test]
#[req("BOOT-04")]
fn chunk_req_wire_format() {
    assert_wire_format(chunk_req(0), &[0, 5, 0x82, 2, 0x81, 0x81, 0]);
    assert_wire_format(chunk_req(820), &[0, 7, 0x82, 2, 0x81, 0x81, 0x19, 3, 0x34]);
}

#[test]
#[req("BOOT-04")]
fn chunk_resp_wire_format() {
    let mut expected = vec![0x82, 3, 0x81, 0x83, 5, 0x99, 0x01, 0x00];
    expected.extend(0..24);
    expected.extend((24..=255).flat_map(|byte| [0x18, byte]));
    // CRC-32 of the bytes 0 to 255 is 0x29058C73, least significant byte first
    expected.extend([0x84, 0x18, 0x73, 0x18, 0x8C, 0x05, 0x18, 0x29]);
    let mut framed = (expected.len() as u16).to_be_bytes().to_vec();
    framed.extend(expected);

    assert_wire_format(chunk_resp(5, counting_data()), &framed);
}

#[test]
#[req("BOOT-05", "HOST-04")]
fn goodbye_wire_format() {
    assert_wire_format(
        goodbye(GoodbyeReason::InstallingNewFirmware),
        &[0, 7, 0x82, 4, 0x81, 0x81, 0x82, 0, 0x80],
    );
    assert_wire_format(
        goodbye(GoodbyeReason::DownloadHashMismatch),
        &[0, 7, 0x82, 4, 0x81, 0x81, 0x82, 1, 0x80],
    );
    assert_wire_format(
        goodbye(GoodbyeReason::ImageTooLarge),
        &[0, 7, 0x82, 4, 0x81, 0x81, 0x82, 2, 0x80],
    );
}

#[test]
fn largest_messages_fit_the_device_buffer() {
    let version = || VersionNumber::from_text("65535.65535.65535-alpha").unwrap();
    for frame in [
        frame(&ready_to_download(u32::MAX, version(), [0xFF; 32])),
        frame(&chunk_resp(u32::MAX, [0xFF; CHUNK_SIZE])),
    ] {
        assert!(frame.len() <= DEVICE_BUFFER_SIZE, "{} bytes", frame.len());
    }
}

// CRC

fn chunk(data: [u8; CHUNK_SIZE]) -> ChunkResp {
    match chunk_resp(0, data) {
        BootloaderMessages::ChunkResp(chunk) => chunk,
        other => panic!("built {other:?}"),
    }
}

#[test]
#[req("BOOT-04")]
fn crc_matches_another_implementation() {
    // Calculated with zlib
    for (data, crc) in [
        (counting_data(), 0x29058C73_u32),
        ([0x00; CHUNK_SIZE], 0x0D968558),
        ([0xFF; CHUNK_SIZE], 0xFEA8A821),
    ] {
        assert_eq!(chunk(data).crc32, crc.to_le_bytes());
        assert!(chunk(data).is_crc_ok());
    }
}

#[test]
#[req("BOOT-04")]
fn crc_finds_every_single_bit_error() {
    for bit in 0..CHUNK_SIZE * 8 {
        let mut damaged = chunk(counting_data());
        damaged.chunk_data[bit / 8] ^= 1 << (bit % 8);
        assert!(!damaged.is_crc_ok(), "data bit {bit}");
    }
    for bit in 0..32 {
        let mut damaged = chunk(counting_data());
        damaged.crc32[bit / 8] ^= 1 << (bit % 8);
        assert!(!damaged.is_crc_ok(), "CRC bit {bit}");
    }
}

// Framing

#[test]
fn framing_needs_room_for_the_whole_message() {
    let message = chunk_req(820);
    let length = frame(&message).len();

    assert_eq!(frame_message(&message, &mut vec![0; length]), Ok(length));
    for too_small in 0..length {
        assert_eq!(
            frame_message(&message, &mut vec![0; too_small]),
            Err(FrameError::BufferTooSmall(length)),
            "{too_small} bytes"
        );
    }
}

#[test]
fn part_of_a_frame_asks_for_more() {
    let framed = frame(&chunk_resp(5, counting_data()));
    for received in 0..framed.len() {
        let result = decode_framed_message::<BootloaderMessages>(&framed[..received]);
        assert!(
            matches!(result, Err(FrameError::BufferTooSmall(_))),
            "{received} bytes: {result:?}"
        );
    }
}

#[test]
fn joined_frames_are_read_one_at_a_time() {
    let first = frame(&chunk_req(1));
    let joined = [first.clone(), frame(&chunk_req(820))].concat();

    assert_eq!(
        decode_framed_message(&joined),
        Ok((first.len(), chunk_req(1)))
    );
    assert_eq!(
        decode_framed_message(&joined[first.len()..]),
        Ok((joined.len() - first.len(), chunk_req(820)))
    );
}

fn assert_refused(what: &str, frame: &[u8]) {
    assert_eq!(
        decode_framed_message::<BootloaderMessages>(frame),
        Err(FrameError::DecodingError),
        "{what}"
    );
}

#[test]
fn damaged_frames_are_refused() {
    assert_refused("empty message", &[0, 0]);
    assert_refused("not CBOR", &[0, 1, 0xFF]);
    assert_refused("unknown message", &[0, 5, 0x82, 9, 0x81, 0x81, 0]);
    assert_refused("message cut short", &[0, 4, 0x82, 2, 0x81, 0x81, 0]);
    assert_refused(
        "text for a number",
        &[0, 6, 0x82, 2, 0x81, 0x81, 0x61, b'1'],
    );
    // 255 is never given to a real reason, so that a new reason does not change this test
    assert_refused(
        "unknown reason",
        &[0, 8, 0x82, 4, 0x81, 0x81, 0x82, 0x18, 0xFF, 0x80],
    );
    assert_refused(
        "number over 32 bits",
        &[0, 13, 0x82, 2, 0x81, 0x81, 0x1B, 0, 0, 0, 1, 0, 0, 0, 0],
    );
}

#[test]
#[req("BOOT-04")]
fn chunk_of_the_wrong_length_is_refused() {
    for length in [0_u16, 255, 257] {
        let mut message = vec![0x82, 3, 0x81, 0x83, 0, 0x99];
        message.extend(length.to_be_bytes());
        message.extend(vec![0; length.into()]);
        message.extend([0x84, 0, 0, 0, 0]);
        let mut framed = (message.len() as u16).to_be_bytes().to_vec();
        framed.extend(message);
        assert_refused(&format!("{length} bytes of data"), &framed);
    }
}

#[test]
fn message_of_another_group_is_refused() {
    // Goodbye is number 4 for the bootloader. The general group has no such number.
    let framed = frame(&goodbye(GoodbyeReason::InstallingNewFirmware));
    assert_eq!(
        decode_framed_message::<GeneralMessages>(&framed),
        Err(FrameError::DecodingError)
    );
}

// Property tests

fn any_version() -> impl Strategy<Value = VersionNumber> {
    let suffix = prop_oneof![
        Just(String::new()),
        Just("-dev".into()),
        Just("-alpha".into()),
        Just("-beta".into()),
        (1..=999).prop_map(|number| format!("-rc{number}")),
    ];
    (any::<(u16, u16, u16)>(), suffix).prop_map(|((major, minor, patch), suffix)| {
        VersionNumber::from_text(&format!("{major}.{minor}.{patch}{suffix}")).unwrap()
    })
}

fn any_general_message() -> impl Strategy<Value = GeneralMessages> {
    let mode = prop_oneof![Just(SystemMode::Bootloader), Just(SystemMode::Application)];
    prop_oneof![
        Just(()).prop_map(|()| hello()),
        (mode, any_version()).prop_map(|(mode, version)| hello_resp(mode, version)),
    ]
}

fn any_bootloader_message() -> impl Strategy<Value = BootloaderMessages> {
    prop_oneof![
        (any::<u32>(), any_version(), any::<[u8; 32]>())
            .prop_map(|(size, version, hash)| ready_to_download(size, version, hash)),
        Just(()).prop_map(|()| {
            BootloaderMessagesBuilder::new()
                .ready_to_download_response()
                .build()
        }),
        any::<u32>().prop_map(chunk_req),
        (any::<u32>(), prop::collection::vec(any::<u8>(), CHUNK_SIZE))
            .prop_map(|(number, data)| chunk_resp(number, data.try_into().unwrap())),
        any::<bool>().prop_map(|installing| goodbye(if installing {
            GoodbyeReason::InstallingNewFirmware
        } else {
            GoodbyeReason::DownloadHashMismatch
        })),
    ]
}

/// Decodes as every group of messages. A result must never claim more bytes than there are.
fn decode_as_every_group(bytes: &[u8]) {
    let used = [
        decode_framed_message::<GeneralMessages>(bytes).map(|(used, _)| used),
        decode_framed_message::<BootloaderMessages>(bytes).map(|(used, _)| used),
        decode_framed_message::<ApplicationMessages>(bytes).map(|(used, _)| used),
    ];
    for used in used.into_iter().flatten() {
        assert!(used <= bytes.len(), "used {used} of {}", bytes.len());
    }
}

proptest! {
    #[test]
    #[req("BOOT-07")]
    fn general_messages_survive_a_round_trip(message in any_general_message()) {
        let framed = frame(&message);
        prop_assert_eq!(decode_framed_message(&framed), Ok((framed.len(), message)));
    }

    #[test]
    #[req("BOOT-04", "BOOT-07")]
    fn bootloader_messages_survive_a_round_trip(message in any_bootloader_message()) {
        let framed = frame(&message);
        prop_assert_eq!(decode_framed_message(&framed), Ok((framed.len(), message)));
    }

    #[test]
    fn random_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..1200)) {
        decode_as_every_group(&bytes);
    }

    /// Unlike random bytes, these nearly always have a complete message to decode.
    #[test]
    fn random_messages_never_panic(message in prop::collection::vec(any::<u8>(), 0..600)) {
        let mut framed = (message.len() as u16).to_be_bytes().to_vec();
        framed.extend(message);
        decode_as_every_group(&framed);
    }

    #[test]
    fn a_damaged_message_never_panics(
        message in any_bootloader_message(),
        position in any::<prop::sample::Index>(),
        value in any::<u8>(),
    ) {
        let mut framed = frame(&message);
        let position = position.index(framed.len());
        framed[position] = value;
        decode_as_every_group(&framed);
    }
}
