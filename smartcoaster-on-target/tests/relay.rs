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

//! The relay changes only what is announced about an image, however the messages arrive.

use smartcoaster_messages::bootloader::builder::BootloaderMessagesBuilder;
use smartcoaster_messages::custom_data_types::{AsconHash256Bytes, VersionNumber};
use smartcoaster_messages::{BootloaderMessages, decode_framed_message, frame_message};
use smartcoaster_on_target::relay::{Messages, asks_for_chunk, changed};
use smartcoaster_on_target::tool::Announced;

const HASH: [u8; 32] = [7; 32];

fn framed(message: &BootloaderMessages) -> Vec<u8> {
    let mut buffer = [0; 1024];
    let length = frame_message(message, &mut buffer).unwrap();
    buffer[..length].to_vec()
}

fn announcement(size: u32, hash: [u8; 32]) -> BootloaderMessages {
    BootloaderMessagesBuilder::new()
        .ready_to_download()
        .image_size_bytes(size)
        .version(VersionNumber::new(1, 2, 3))
        .hash(AsconHash256Bytes::from_bytes(hash))
        .protocol_schema(2)
        .build()
}

fn chunk() -> Vec<u8> {
    let chunk = BootloaderMessagesBuilder::new().chunk_resp();
    framed(&chunk.chunk_number(3).chunk_data([9; 256]).build())
}

#[test]
fn only_the_announced_size_or_hash_changes() {
    for (announced, expected) in [
        (Announced::Right, announcement(500, HASH)),
        (Announced::TooLarge, announcement(2 * 1024 * 1024 + 1, HASH)),
        (Announced::WrongHash, announcement(500, [0x55; 32])),
    ] {
        let message = changed(framed(&announcement(500, HASH)), announced);
        let (length, message_after): (usize, BootloaderMessages) =
            decode_framed_message(&message).unwrap();
        assert_eq!(length, message.len());
        assert_eq!(message_after, expected);
        assert_eq!(changed(chunk(), announced), chunk());
    }
}

#[test]
fn messages_in_pieces_are_put_together() {
    let (first, second) = (framed(&announcement(500, HASH)), chunk());
    let all = [first.clone(), second.clone()].concat();
    for size in [1, 2, 7, 300, all.len()] {
        let mut messages = Messages::default();
        let found: Vec<_> = all.chunks(size).flat_map(|c| messages.add(c)).collect();
        assert_eq!(found, [first.clone(), second.clone()], "{size}");
    }
}

#[test]
fn a_request_for_a_chunk_is_recognised() {
    let request = BootloaderMessagesBuilder::new().chunk_req().chunk_number(0);
    assert!(asks_for_chunk(&framed(&request.build())));
    assert!(!asks_for_chunk(&chunk()));
    assert!(!asks_for_chunk(&framed(&announcement(500, HASH))));
}
