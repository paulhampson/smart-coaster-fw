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

//! The comparison with reference images notices every kind of difference. Section 3.4 of the verification plan.

mod common;

use common::golden::{Golden, from_png, to_png};
use smartcoaster_core::hmi::display_recorder::{HEIGHT, WIDTH};
use std::fs;
use std::path::{Path, PathBuf};

/// An empty directory for one test.
fn directory(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("golden-comparison")
        .join(name);
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

/// One lit pixel, near the top left so that a swap of rows and columns shows.
fn screen(lit: usize) -> Vec<u8> {
    let mut pixels = vec![0; WIDTH * HEIGHT];
    pixels[lit] = 1;
    pixels
}

fn golden(screens: &[(&str, usize)]) -> Golden {
    let mut golden = Golden::new("comparison");
    for (name, lit) in screens {
        golden.add_pixels(*name, screen(*lit));
    }
    golden
}

#[test]
fn png_files_have_the_expected_bytes() {
    let png = to_png(&screen(WIDTH + 9));
    assert_eq!(png.len(), 1174);
    assert_eq!(png[..8], *b"\x89PNG\r\n\x1a\n");
    // Second row: no filter, then pixel 9 is in the second byte
    assert_eq!(png[66 + 17..][..4], [0, 0, 0x40, 0]);
    // The checksum of an empty last chunk is the same in every PNG file
    assert_eq!(png[png.len() - 8..], *b"IEND\xAE\x42\x60\x82");
    assert_eq!(from_png(&png), Some(screen(WIDTH + 9)));

    let mut damaged = png.clone();
    damaged[100] ^= 1;
    assert_eq!(from_png(&damaged), None);
    assert_eq!(from_png(&png[..1000]), None);
}

#[test]
fn matching_images_are_accepted() {
    let references = directory("matching");
    let golden = golden(&[("first", 1), ("second", 2)]);
    golden.update(&references);
    let output = directory("matching-output");
    assert_eq!(golden.problems(&references, &output), [""; 0]);
    assert_eq!(fs::read_dir(output).unwrap().count(), 0);
}

#[test]
fn every_difference_is_listed() {
    let references = directory("different");
    golden(&[("changed", 1), ("same", 2), ("unused", 3), ("wrong", 4)]).update(&references);
    fs::write(references.join("wrong.png"), "not a PNG").unwrap();

    let output = directory("different-output");
    let actual = golden(&[("changed", 5), ("missing", 1), ("same", 2), ("wrong", 4)]);
    let unused = references.join("unused.png");
    assert_eq!(
        actual.problems(&references, &output),
        [
            "changed: 2 pixels differ",
            "missing: has no reference image",
            "wrong: update-golden did not write its image",
            &format!("{}: no screen uses this image", unused.display()),
        ]
    );
    let expected = fs::read(output.join("changed-expected.png")).unwrap();
    assert_eq!(from_png(&expected), Some(screen(1)));
    let actual = fs::read(output.join("changed-actual.png")).unwrap();
    assert_eq!(from_png(&actual), Some(screen(5)));
    assert!(output.join("changed-difference.png").exists());
    assert!(output.join("missing-actual.png").exists());
}

#[test]
fn an_update_replaces_and_removes_images() {
    let references = directory("update");
    golden(&[("changed", 1), ("unused", 2)]).update(&references);
    let new = golden(&[("changed", 3), ("added", 4)]);
    new.update(&references);
    let output = directory("update-output");
    assert_eq!(new.problems(&references, &output), [""; 0]);
}
