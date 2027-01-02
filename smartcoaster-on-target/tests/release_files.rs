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

//! The files of a release are read, checked and compared with each other.

mod common;

use common::new_folder;
use smartcoaster_on_target::release::{PreviousFiles, Release, ReleaseFiles, Versions};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const COMMIT: &str = "92e4150d0c75f104b26a91e937ae77331cb98634";
const NAMES: [&str; 4] = [
    "smartcoaster-bootloader.elf",
    "smartcoaster-bootloader.bin",
    "smartcoaster-application.elf",
    "smartcoaster-application.bin",
];

/// An ELF file for a 32-bit ARM processor with these parts: where each is in flash, and its bytes.
fn elf(parts: &[(u32, &[u8])]) -> Vec<u8> {
    const HEADER: usize = 52;
    const PART_HEADER: usize = 32;
    let mut elf = b"\x7fELF\x01\x01\x01\0\0\0\0\0\0\0\0\0".to_vec();
    let half = |elf: &mut Vec<u8>, value: usize| elf.extend((value as u16).to_le_bytes());
    let word = |elf: &mut Vec<u8>, value: usize| elf.extend((value as u32).to_le_bytes());
    half(&mut elf, 2);
    half(&mut elf, 40);
    for value in [1, 0, HEADER, 0, 0] {
        word(&mut elf, value);
    }
    for value in [HEADER, PART_HEADER, parts.len() + 1, 40, 0, 0] {
        half(&mut elf, value);
    }
    let mut at = HEADER + PART_HEADER * (parts.len() + 1);
    for (address, bytes) in parts {
        // Loaded, and used at another address, as `.data` is
        let header = [
            1,
            at,
            0x2000_0000,
            *address as usize,
            bytes.len(),
            bytes.len(),
            4,
            4,
        ];
        header.into_iter().for_each(|value| word(&mut elf, value));
        at += bytes.len();
    }
    // Memory that starts as zeros is not in flash
    for value in [1, at, 0x2000_1000, 0x2000_1000, 0, 64, 6, 4] {
        word(&mut elf, value);
    }
    parts.iter().for_each(|(_, bytes)| elf.extend(*bytes));
    elf
}

/// A folder with a whole release in it.
fn release(name: &str) -> PathBuf {
    let folder = new_folder(name);
    fs::create_dir_all(&folder).unwrap();
    let files = [
        elf(&[(0x1000_0000, b"boot")]),
        b"boot".to_vec(),
        elf(&[(0x1001_1000, b"code"), (0x1001_1006, b"data")]),
        b"code\0\0data".to_vec(),
    ];
    for (name, bytes) in NAMES.iter().zip(files) {
        fs::write(folder.join(name), bytes).unwrap();
    }
    write_sums(&folder);
    folder
}

/// As the release job in CI does.
fn write_sums(folder: &Path) {
    let output = Command::new("sha256sum")
        .args(NAMES)
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(output.status.success());
    fs::write(folder.join("SHA256SUMS"), output.stdout).unwrap();
}

fn wrong_files(folder: &Path) -> Vec<String> {
    ReleaseFiles::read(folder, COMMIT)
        .unwrap()
        .release
        .wrong_files
}

fn error(folder: &Path) -> String {
    let result = ReleaseFiles::read(folder, COMMIT);
    result.err().expect("an error")
}

#[test]
fn a_whole_release_is_read() {
    let files = ReleaseFiles::read(&release("whole"), COMMIT).unwrap();
    assert_eq!(files.bootloader.address, 0x1000_0000);
    assert_eq!(files.bootloader.bin, b"boot");
    assert_eq!(files.application.address, 0x1001_1000);
    assert_eq!(files.application.bin, b"code\0\0data");
    assert_eq!(files.release.wrong_files, [""; 0]);
    assert_eq!(files.release.commit, COMMIT);
}

#[test]
fn a_file_with_another_sum_is_named() {
    let folder = release("other-sum");
    let sums = fs::read_to_string(folder.join("SHA256SUMS")).unwrap();
    for (line, name) in sums.lines().zip(NAMES) {
        let other = if line.starts_with('0') { "1" } else { "0" };
        let wrong = sums.replace(line, &format!("{other}{}", &line[1..]));
        fs::write(folder.join("SHA256SUMS"), wrong).unwrap();
        assert_eq!(wrong_files(&folder), [name]);
        fs::write(folder.join("SHA256SUMS"), sums.replace(line, "")).unwrap();
        assert_eq!(wrong_files(&folder), [name], "not listed");
    }
    // The right sum beside another name is of no use
    let moved = sums.replace(
        "smartcoaster-application.bin",
        "old/smartcoaster-application.bin",
    );
    fs::write(folder.join("SHA256SUMS"), moved).unwrap();
    assert_eq!(wrong_files(&folder), [NAMES[3]]);
}

#[test]
fn a_missing_file_is_named() {
    for name in NAMES.into_iter().chain(["SHA256SUMS"]) {
        let folder = release("missing");
        fs::remove_file(folder.join(name)).unwrap();
        let start = format!("cannot read {}: ", folder.join(name).display());
        assert!(error(&folder).starts_with(&start), "{}", error(&folder));
    }
}

#[test]
fn files_from_different_builds_are_refused() {
    for other in [&b"code\0\0dota"[..], b"code\0\0dat", b"code\0\0data\0", b""] {
        let folder = release("different-builds");
        fs::write(folder.join(NAMES[3]), other).unwrap();
        write_sums(&folder);
        assert_eq!(
            error(&folder),
            "smartcoaster-application.elf and smartcoaster-application.bin are not from the same build"
        );
    }
}

#[test]
fn a_file_that_is_no_elf_file_is_refused() {
    let folder = release("no-elf");
    fs::write(folder.join(NAMES[0]), "boot").unwrap();
    assert!(
        error(&folder).starts_with("smartcoaster-bootloader.elf"),
        "{}",
        error(&folder)
    );
}

#[test]
fn the_versions_are_those_of_the_source() {
    let versions = Versions::of_this_source();
    let package = fs::read_to_string("../PACKAGE_VERSION").unwrap();
    assert_eq!(versions.package, package.trim());
    for (version, name) in [
        (versions.application, "application"),
        (versions.bootloader, "bootloader"),
    ] {
        let manifest = fs::read_to_string(format!("../smartcoaster-{name}/Cargo.toml")).unwrap();
        assert!(
            manifest.contains(&format!("\nversion = \"{version}\"\n")),
            "{name}"
        );
    }
    assert_eq!(versions.license, "GPL-3.0");
}

fn about(package: &str, commit: &str) -> Vec<Vec<u8>> {
    let versions = Versions {
        package: package.into(),
        application: "0.4.0".into(),
        bootloader: "0.5.0".into(),
        license: "GPL-3.0".into(),
    };
    let release = Release {
        wrong_files: Vec::new(),
        commit: commit.into(),
        versions,
    };
    release.about_screens()
}

#[test]
fn the_about_screen_has_the_commit_in_any_short_form() {
    let screens = about("2026.2.0", COMMIT);
    assert_eq!(screens.len(), 6, "7 to 12 characters");
    let other = about("2026.2.0", &COMMIT.replace("92e4150", "92e4151"));
    assert!(screens.iter().all(|screen| !other.contains(screen)));
}

#[test]
fn only_a_release_has_a_tag_on_the_about_screen() {
    let tag_row = |package| about(package, COMMIT)[0][128 * 40..128 * 50].to_vec();
    assert_ne!(tag_row("2026.2.0"), tag_row("2026.1.999-dev"));
    assert_ne!(tag_row("2026.2.0"), tag_row("2026.3.0"));
    assert_ne!(tag_row("2026.2.0-rc1"), tag_row("2026.2.0"));
    assert_eq!(tag_row("2026.1.999-dev"), tag_row("2026.2.999-dev"));
}

#[test]
fn only_the_files_of_the_previous_release_are_taken_for_it() {
    let folder = release("previous");
    let name = folder.join("smartcoaster-bootloader.elf");
    let Err(problem) = PreviousFiles::read(&folder) else {
        panic!("other files were taken");
    };
    let name = name.display();
    assert_eq!(
        problem,
        format!("{name} is not the file of release v2026.1.0")
    );

    fs::remove_file(folder.join("smartcoaster-bootloader.elf")).unwrap();
    let Err(problem) = PreviousFiles::read(&folder) else {
        panic!("a file is missing");
    };
    assert!(
        problem.starts_with(&format!("cannot read {name}: ")),
        "{problem}"
    );
}
