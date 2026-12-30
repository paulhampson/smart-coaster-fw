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

//! Checks that a release has no test command code in it (ST-4 in section 3.1 of the verification plan).
//!
//! The debug information in an ELF file names every module, also of code that was merged into other functions. The modules
//! with the test commands are both called `test_cli`.

use std::fs;

const TEST_CODE: &[u8] = b"test_cli";

/// The section that holds the names. Without it, nothing can be found.
const NAMES: &[u8] = b".debug_str";

#[derive(Debug)]
pub struct Image {
    pub name: &'static str,
    pub elf_path: &'static str,
    /// The test image must have the code, which shows that the check can find it
    pub for_tests: bool,
}

fn check(image: &Image, elf: &[u8]) -> Result<(), String> {
    let has = |text: &[u8]| elf.windows(text.len()).any(|part| part == text);
    let Image { name, elf_path, .. } = image;
    if !has(NAMES) {
        return Err(format!(
            "Cannot check {elf_path}: its names were removed, or it is not an ELF file"
        ));
    }
    match (has(TEST_CODE), image.for_tests) {
        (true, false) => Err(format!(
            "{name} has test command code: 'test_cli' is in {elf_path}"
        )),
        (false, true) => Err(format!(
            "The {name} has no test command code, so this check cannot find it in a release either"
        )),
        _ => Ok(()),
    }
}

pub fn run(image: &Image) -> Result<(), String> {
    let Image { name, elf_path, .. } = image;
    let elf = fs::read(elf_path).map_err(|e| {
        format!("Cannot read {elf_path}: {e}. Build it first with 'cargo xtask build'.")
    })?;
    check(image, &elf)?;
    if image.for_tests {
        println!("✓ The test image has test command code, so the check can find it");
    } else {
        println!("✓ {name} has no test command code");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASE: Image = Image {
        name: "smartcoaster-application",
        elf_path: "release/smartcoaster-application",
        for_tests: false,
    };
    const TEST_IMAGE: Image = Image {
        name: "test image",
        elf_path: "test-image/smartcoaster-application",
        for_tests: true,
    };
    const WITHOUT: &[u8] = b"\x7FELF\0smartcoaster_core\0hmi\0.debug_str\0\xFF";
    const WITH: &[u8] = b"\x7FELF\0smartcoaster_core\0test_cli\0.debug_str\0\xFF";
    const NO_NAMES: &[u8] = b"\x7FELF\0.text\0\xFF";

    #[test]
    fn a_release_must_not_have_test_code() {
        assert_eq!(check(&RELEASE, WITHOUT), Ok(()));
        assert_eq!(
            check(&RELEASE, WITH),
            Err("smartcoaster-application has test command code: \
                 'test_cli' is in release/smartcoaster-application"
                .into())
        );
    }

    #[test]
    fn a_name_inside_a_longer_one_is_found() {
        let elf = b"_ZN17smartcoaster_core8test_cli8commands\0.debug_str";
        assert!(check(&RELEASE, elf).is_err());
    }

    #[test]
    fn the_test_image_must_have_test_code() {
        assert_eq!(check(&TEST_IMAGE, WITH), Ok(()));
        let problem = check(&TEST_IMAGE, WITHOUT).unwrap_err();
        assert!(problem.contains("no test command code"), "{problem}");
    }

    #[test]
    fn a_file_without_names_proves_nothing() {
        for image in [&RELEASE, &TEST_IMAGE] {
            for elf in [NO_NAMES, b""] {
                let problem = check(image, elf).unwrap_err();
                assert!(problem.contains("names were removed"), "{problem}");
            }
        }
    }
}
