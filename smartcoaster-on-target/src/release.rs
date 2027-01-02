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

//! The files of a release, and what they should be.

use crate::screen::Canvas;
use object::Endianness;
use object::elf::{FileHeader32, PT_LOAD};
use object::read::elf::{ElfFile, ProgramHeader};
use smartcoaster_core::hmi::screens::UiDrawer;
use smartcoaster_core::hmi::screens::settings_screens::about::{AboutScreen, BuildInfo};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const FLASH_SIZE: usize = 16 * 1024 * 1024;
const SUMS: &str = "SHA256SUMS";
const BOOTLOADER: &str = "smartcoaster-bootloader";
const APPLICATION: &str = "smartcoaster-application";

/// What the files should be. It does not come from the files themselves.
#[derive(Clone, Debug)]
pub struct Release {
    /// The files with another SHA-256 than in `SHA256SUMS`
    pub wrong_files: Vec<String>,
    /// The whole hash
    pub commit: String,
    pub versions: Versions,
}

#[derive(Clone, Debug)]
pub struct Versions {
    pub package: String,
    pub application: String,
    pub bootloader: String,
    pub license: String,
}

/// One of the two firmware images.
pub struct Firmware {
    /// Has the addresses and the texts of the log
    pub elf: Vec<u8>,
    /// What is flashed
    pub bin: Vec<u8>,
    /// Where it is flashed
    pub address: u64,
}

pub struct ReleaseFiles {
    pub bootloader: Firmware,
    pub application: Firmware,
    pub release: Release,
}

impl Versions {
    /// Those of the source that this program was built from.
    pub fn of_this_source() -> Self {
        const APPLICATION: &str = include_str!("../../smartcoaster-application/Cargo.toml");
        const BOOTLOADER: &str = include_str!("../../smartcoaster-bootloader/Cargo.toml");
        Self {
            package: include_str!("../../PACKAGE_VERSION").trim().into(),
            application: cargo_value(APPLICATION, "version").into(),
            bootloader: cargo_value(BOOTLOADER, "version").into(),
            license: cargo_value(APPLICATION, "license").into(),
        }
    }
}

/// The first value with this name, which is the one of the package.
fn cargo_value<'a>(manifest: &'a str, name: &str) -> &'a str {
    let start = format!("{name} = \"");
    let value = manifest.lines().find_map(|line| line.strip_prefix(&start));
    let value = value.and_then(|value| value.strip_suffix('"'));
    value.unwrap_or_else(|| panic!("a Cargo.toml has no {name}"))
}

impl Release {
    /// What the About screen may show. The hash of the commit is shortened, by Git, to 7 characters or a few more.
    pub fn about_screens(&self) -> Vec<Vec<u8>> {
        // A build for development has no version that could be a tag
        let is_release = !self.versions.package.ends_with("-dev");
        let tag = if is_release {
            format!("v{}", self.versions.package)
        } else {
            String::new()
        };
        SHORT_HASH
            .filter_map(|length| self.commit.get(..length))
            .map(|short_hash| self.about_screen(short_hash, &tag))
            .collect()
    }

    fn about_screen(&self, short_hash: &str, tags: &str) -> Vec<u8> {
        // The screen keeps references to these until the program ends. There are only a few
        let keep = |text: &str| -> &'static str { text.to_string().leak() };
        let info: &'static BuildInfo = Box::leak(Box::new(BuildInfo {
            package_version: keep(&self.versions.package),
            bootloader_version: Some(keep(&self.versions.bootloader)),
            version: keep(&self.versions.application),
            // Not on the first page
            repository: "",
            license: keep(&self.versions.license),
            git_tags: Some(keep(tags)),
            git_commit_hash_short: Some(keep(short_hash)),
            git_dirty: Some(false),
        }));
        let mut canvas = Canvas::new();
        let Ok(()) = AboutScreen::new(info).draw(&mut canvas);
        canvas.0
    }
}

const SHORT_HASH: std::ops::RangeInclusive<usize> = 7..=12;

impl ReleaseFiles {
    /// Reads the files of a release, with the names that they have there.
    pub fn read(folder: &Path, commit: &str) -> Result<Self, String> {
        let read = |name: &str| {
            let path = folder.join(name);
            std::fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))
        };
        let sums = String::from_utf8_lossy(&read(SUMS)?).into_owned();
        let mut wrong_files = Vec::new();
        let mut firmware = |image: &str| {
            let mut file = |extension: &str| {
                let name = format!("{image}.{extension}");
                let bytes = read(&name)?;
                if !is_listed(&sums, &name, &sha256(&bytes)?) {
                    wrong_files.push(name);
                }
                Ok::<_, String>(bytes)
            };
            let (elf, bin) = (file("elf")?, file("bin")?);
            Firmware::new(elf, bin).map_err(|e| format!("{image}.elf and {image}.bin {e}"))
        };
        Ok(Self {
            bootloader: firmware(BOOTLOADER)?,
            application: firmware(APPLICATION)?,
            release: Release {
                wrong_files,
                commit: commit.into(),
                versions: Versions::of_this_source(),
            },
        })
    }
}

/// Whether the text of `SHA256SUMS` has this file with this SHA-256.
fn is_listed(sums: &str, name: &str, sha256: &str) -> bool {
    // A `*` before the name says that the file was read as it is, which is always so on Linux
    sums.lines().any(|line| {
        line.split_once(' ')
            .is_some_and(|(sum, rest)| sum == sha256 && rest.strip_prefix([' ', '*']) == Some(name))
    })
}

fn sha256(bytes: &[u8]) -> Result<String, String> {
    let failed = |e| format!("cannot run sha256sum: {e}");
    let mut child = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    // It writes nothing before it has read everything
    let mut input = child.stdin.take().expect("it is a pipe");
    input.write_all(bytes).map_err(failed)?;
    drop(input);
    let output = child.wait_with_output().map_err(failed)?;
    let text = String::from_utf8_lossy(&output.stdout);
    match text.split_ascii_whitespace().next() {
        Some(sum) if output.status.success() && sum.len() == 64 => Ok(sum.into()),
        _ => Err("sha256sum gave no SHA-256".into()),
    }
}

impl Firmware {
    /// Both files must hold the same program.
    pub fn new(elf: Vec<u8>, bin: Vec<u8>) -> Result<Self, String> {
        let (address, contents) = flash_contents(&elf)?;
        if contents != bin {
            return Err("are not from the same build".into());
        }
        Ok(Self { elf, bin, address })
    }
}

/// The files of the release before, which are the same in every run.
pub struct PreviousFiles {
    pub bootloader: Firmware,
    pub application: Firmware,
}

/// The SHA-256 of the files of release v2026.1.0, as GitHub shows them
const PREVIOUS: [(&str, &str); 4] = [
    (
        "smartcoaster-bootloader.elf",
        "c2b9bf8108f77dc01c498f0e05e0e425f47b02edd812c68dede3deeb2a57a075",
    ),
    (
        "smartcoaster-bootloader.bin",
        "ea3113e56e798181c54ab268eba3bfa4601343fa4eeb7eb2bbaa7234ecd8367f",
    ),
    (
        "smartcoaster-application.elf",
        "eb55fae6e7d0d0be313d8291d38a35cf21c6eed9b190c7f55183dc76a7b47f4b",
    ),
    (
        "smartcoaster-application.bin",
        "b849c6122c02ed71af5fd8017a54a416c21f2e361389b8b468010b5a6a0dda6e",
    ),
];

impl PreviousFiles {
    pub fn read(folder: &Path) -> Result<Self, String> {
        let mut files = Vec::new();
        for (name, expected) in PREVIOUS {
            let path = folder.join(name);
            let path_name = path.display();
            let bytes =
                std::fs::read(&path).map_err(|e| format!("cannot read {path_name}: {e}"))?;
            if sha256(&bytes)? != expected {
                return Err(format!("{path_name} is not the file of release v2026.1.0"));
            }
            files.push(bytes);
        }
        let mut files = files.into_iter();
        let mut firmware = || {
            let (elf, bin) = (files.next().unwrap_or_default(), files.next());
            Firmware::new(elf, bin.unwrap_or_default())
                .map_err(|e| format!("the files of release v2026.1.0 {e}"))
        };
        Ok(Self {
            bootloader: firmware()?,
            application: firmware()?,
        })
    }
}

/// What an ELF file puts in flash, and where. Gaps are zero, as `objcopy` leaves them.
pub fn flash_contents(elf: &[u8]) -> Result<(u64, Vec<u8>), String> {
    let failed = |e| format!("cannot be compared: {e}");
    let file = ElfFile::<FileHeader32<Endianness>>::parse(elf).map_err(failed)?;
    let endian = file.endian();
    let mut parts = Vec::new();
    for header in file.elf_program_headers() {
        let bytes = header.data(endian, elf);
        let bytes = bytes.map_err(|()| "cannot be compared: part of the ELF file is missing")?;
        if header.p_type(endian) == PT_LOAD && !bytes.is_empty() {
            parts.push((header.p_paddr(endian), bytes));
        }
    }
    parts.sort_unstable_by_key(|(address, _)| *address);

    let start = parts.first().ok_or("have nothing to compare")?.0;
    let mut contents = Vec::new();
    for (address, bytes) in parts {
        let at = (address - start) as usize;
        if at < contents.len() {
            return Err("cannot be compared: parts of the ELF file overlap".into());
        }
        // A wrong address must not make the program ask for all memory
        if at > FLASH_SIZE {
            return Err("cannot be compared: the ELF file is too large for the flash".into());
        }
        contents.resize(at, 0);
        contents.extend(bytes);
    }
    Ok((start.into(), contents))
}
