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

//! UT-MSG: version numbers, and the version that a firmware image holds.

use proptest::prelude::*;
use smartcoaster_messages::custom_data_types::VersionNumber;
use smartcoaster_messages::image_version;
use smartcoaster_test_macros::req;

/// Version 0.3.1. Tools in use look for these bytes, so they must not change.
const BLOCK: &[u8; 24] = b"SmartCoaster ver\x00\x00\x03\x00\x01\x00\x00\x00";
const VECTOR_TABLE_SIZE: usize = 192;

/// An image that has `block` after `offset` bytes.
fn image_with(block: &[u8], offset: usize) -> Vec<u8> {
    [&vec![0xA5; offset], block, &[0xA5; 100]].concat()
}

#[test]
#[req("BOOT-07")]
fn reads_a_version_from_text() {
    for (text, version) in [
        ("0.3.1", (0, 3, 1)),
        ("2026.1.10", (2026, 1, 10)),
        ("65535.65535.65535", (u16::MAX, u16::MAX, u16::MAX)),
        ("1.2.3-rc1", (1, 2, 3)),
        ("1.2.3+build.5", (1, 2, 3)),
    ] {
        let (major, minor, patch) = version;
        assert_eq!(
            VersionNumber::from_text(text),
            Some(VersionNumber::new(major, minor, patch)),
            "{text}"
        );
    }
}

#[test]
#[req("BOOT-07")]
fn refuses_text_that_is_not_a_version() {
    for text in [
        "",
        "1",
        "1.2",
        "1.2.",
        "1..3",
        ".1.2.3",
        "1.2.3.4",
        "1.2.3rc1",
        "a.b.c",
        "-1.2.3",
        "1.2.3 ",
        "65536.0.0",
        "0.0.65536",
        "0.99999999999999999999.0",
    ] {
        assert_eq!(VersionNumber::from_text(text), None, "{text:?}");
    }
}

#[test]
#[req("BOOT-07")]
fn version_block_format() {
    assert_eq!(&image_version::block(VersionNumber::new(0, 3, 1)), BLOCK);

    let block = image_version::block(VersionNumber::new(0x0102, 0x0304, 0x0506));
    assert_eq!(block[16..], [2, 1, 4, 3, 6, 5, 0, 0]);
}

#[test]
#[req("BOOT-07")]
fn finds_the_version_in_an_image() {
    let image = image_with(BLOCK, VECTOR_TABLE_SIZE);
    let version = Some(VersionNumber::new(0, 3, 1));
    assert_eq!(image_version::find(&image), version);

    let shortest = &image[..VECTOR_TABLE_SIZE + BLOCK.len()];
    assert_eq!(image_version::find(shortest), version);
}

#[test]
#[req("BOOT-07")]
fn finds_no_version_in_other_images() {
    let image = image_with(BLOCK, VECTOR_TABLE_SIZE);
    for length in [0, 1, VECTOR_TABLE_SIZE, VECTOR_TABLE_SIZE + BLOCK.len() - 1] {
        assert_eq!(
            image_version::find(&image[..length]),
            None,
            "{length} bytes"
        );
    }
    for offset in [0, VECTOR_TABLE_SIZE - 4, VECTOR_TABLE_SIZE + 4] {
        let image = image_with(BLOCK, offset);
        assert_eq!(image_version::find(&image), None, "block at {offset}");
    }
    for byte in 0..16 {
        let mut image = image.clone();
        image[VECTOR_TABLE_SIZE + byte] ^= 1;
        assert_eq!(image_version::find(&image), None, "text differs at {byte}");
    }
}

proptest! {
    #[test]
    #[req("BOOT-07")]
    fn any_version_can_be_written_and_read(major: u16, minor: u16, patch: u16) {
        let version = || VersionNumber::new(major, minor, patch);
        let text = format!("{major}.{minor}.{patch}");
        prop_assert_eq!(VersionNumber::from_text(&text), Some(version()));

        let image = image_with(&image_version::block(version()), VECTOR_TABLE_SIZE);
        prop_assert_eq!(image_version::find(&image), Some(version()));
    }
}
