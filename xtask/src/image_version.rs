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

//! Checks that the built application image holds its version, which the host tools send to the bootloader.

use smartcoaster_messages::custom_data_types::VersionNumber;
use smartcoaster_messages::image_version;
use std::fs;
use std::path::Path;

const MANIFEST_PATH: &str = "smartcoaster-application/Cargo.toml";

pub fn check(image_path: &Path) -> Result<(), String> {
    let manifest = fs::read_to_string(MANIFEST_PATH)
        .map_err(|e| format!("Could not read {MANIFEST_PATH}: {e}"))?;
    let image = fs::read(image_path)
        .map_err(|e| format!("Could not read {}: {e}", image_path.display()))?;
    check_image(&manifest, &image)
}

fn check_image(manifest: &str, image: &[u8]) -> Result<(), String> {
    // The package's own version is the only one at the start of a line
    let text = manifest
        .lines()
        .find_map(|line| line.strip_prefix("version = "))
        .map(|value| value.trim().trim_matches('"'))
        .ok_or("The application's Cargo.toml has no version")?;
    let expected = VersionNumber::from_text(text)
        .ok_or_else(|| format!("The application's version cannot be read: {text}"))?;

    match image_version::find(image) {
        Some(found) if found == expected => Ok(()),
        Some(found) => Err(format!(
            "The application image holds {found:?}, but its version is {text}"
        )),
        None => Err("The application image does not hold its version".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = "[package]\nname = \"app\"\nversion = \"0.3.1\"\n\n[dependencies]\n\
                            other = { version = \"9.9.9\" }\n";

    fn image(block: &[u8]) -> Vec<u8> {
        [&[0; 192], block, &[0; 50]].concat()
    }

    #[test]
    fn accepts_an_image_with_the_version_of_the_application() {
        let image = image(b"SmartCoaster ver\x00\x00\x03\x00\x01\x00\x00\x00");
        assert_eq!(check_image(MANIFEST, &image), Ok(()));
    }

    #[test]
    fn refuses_an_image_without_a_version() {
        let error = check_image(MANIFEST, &image(&[0; 24])).unwrap_err();
        assert!(error.contains("does not hold its version"), "{error}");
    }

    #[test]
    fn refuses_an_image_with_another_version() {
        let image = image(b"SmartCoaster ver\x00\x00\x03\x00\x02\x00\x00\x00");
        let error = check_image(MANIFEST, &image).unwrap_err();
        assert!(error.contains("0.3.1"), "{error}");
    }

    #[test]
    fn refuses_a_manifest_without_a_version() {
        let image = image(b"SmartCoaster ver\x00\x00\x03\x00\x01\x00\x00\x00");
        let error = check_image("[package]\nname = \"app\"\n", &image).unwrap_err();
        assert!(error.contains("version"), "{error}");
    }
}
