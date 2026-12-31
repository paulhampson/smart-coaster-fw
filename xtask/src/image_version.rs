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

//! Checks that the built firmware images hold their versions. The host tools send the application's version to the
//! bootloader, and the About screen shows the bootloader's.

use crate::check_version::manifest_version;
use smartcoaster_messages::custom_data_types::VersionNumber;
use smartcoaster_messages::image_version;
use std::fs;
use std::path::Path;

/// `find` reads the version from an image of this package.
pub fn check(
    package: &str,
    image_path: &Path,
    find: fn(&[u8]) -> Option<VersionNumber>,
) -> Result<(), String> {
    let manifest_path = format!("{package}/Cargo.toml");
    let manifest = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("Could not read {manifest_path}: {e}"))?;
    let image = fs::read(image_path)
        .map_err(|e| format!("Could not read {}: {e}", image_path.display()))?;
    check_version(&manifest, find(&image)).map_err(|e| format!("{package}: {e}"))
}

pub const FIND_APPLICATION: fn(&[u8]) -> Option<VersionNumber> = image_version::find;
pub const FIND_BOOTLOADER: fn(&[u8]) -> Option<VersionNumber> = image_version::find_bootloader;

fn check_version(manifest: &str, found: Option<VersionNumber>) -> Result<(), String> {
    let text = manifest_version(manifest)?;
    let expected = VersionNumber::from_text(&text)
        .ok_or_else(|| format!("the version cannot be read: {text}"))?;

    match found {
        Some(found) if found == expected => Ok(()),
        Some(found) => Err(format!(
            "the image holds version {found}, but its version is {text}"
        )),
        None => Err("the image does not hold its version".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = "[package]\nname = \"app\"\nversion = \"0.3.1-rc1\"\n\n[dependencies]\n\
                            other = { version = \"9.9.9\" }\n";
    const BLOCK: &[u8] = b"SmartCoaster ver\x00\x00\x03\x00\x01\x00rc1\0\0\0";

    fn check_application(manifest: &str, block: &[u8]) -> Result<(), String> {
        let image = [&[0; 192], block, &[0; 50]].concat();
        check_version(manifest, FIND_APPLICATION(&image))
    }

    #[test]
    fn accepts_an_image_with_its_version() {
        assert_eq!(check_application(MANIFEST, BLOCK), Ok(()));

        let bootloader = [&[0; 256 + 192], BLOCK, &[0; 50]].concat();
        let found = FIND_BOOTLOADER(&bootloader);
        assert_eq!(check_version(MANIFEST, found), Ok(()));
    }

    #[test]
    fn refuses_an_image_without_a_version() {
        let error = check_application(MANIFEST, &[0; 28]).unwrap_err();
        assert!(error.contains("does not hold its version"), "{error}");
    }

    #[test]
    fn refuses_an_image_with_another_version() {
        for block in [
            b"SmartCoaster ver\x00\x00\x03\x00\x02\x00rc1\0\0\0",
            b"SmartCoaster ver\x00\x00\x03\x00\x01\x00rc2\0\0\0",
            b"SmartCoaster ver\x00\x00\x03\x00\x01\x00\0\0\0\0\0\0",
        ] {
            let error = check_application(MANIFEST, block).unwrap_err();
            assert!(error.contains("0.3.1-rc1"), "{error}");
        }
    }

    #[test]
    fn refuses_a_manifest_without_a_version() {
        let error = check_application("[package]\nname = \"app\"\n", BLOCK).unwrap_err();
        assert!(error.contains("version"), "{error}");
    }
}
