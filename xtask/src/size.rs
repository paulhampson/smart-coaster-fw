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

//! Checks the size of the built firmware against its flash limits and static RAM baseline.
//!
//! Sizes come from `arm-none-eabi-size -A -d`, run on the ELF files that `cargo xtask build` makes.

use std::fs;
use std::path::Path;
use std::process::Command;

/// Static RAM recorded for each firmware package, relative to the workspace root.
const BASELINE_PATH: &str = "firmware-size-baseline.txt";

const BASELINE_HEADER: &str = "\
# Static RAM of each firmware package in bytes (.data, .bss and .uninit).
# CI fails if a package uses over 10% more than this. To accept a new size, build the firmware and
# run `cargo xtask size --update`.
";

const RAM_START: u64 = 0x2000_0000;

/// How much static RAM may grow over the baseline before the check fails.
const MAX_RAM_GROWTH_PERCENT: u64 = 10;

/// A firmware image and the flash region it must fit in. The regions are defined in `memory_common.x`.
#[derive(Debug, Clone, Copy)]
pub struct Image {
    pub package: &'static str,
    flash_start: u64,
    flash_limit: u64,
}

pub const BOOTLOADER: Image = Image {
    package: "smartcoaster-bootloader",
    // The 256 bytes before this hold the second-stage boot code, which is not part of the limit.
    flash_start: 0x1000_0100,
    flash_limit: 64 * 1024 - 256,
};

pub const APPLICATION: Image = Image {
    package: "smartcoaster-application",
    flash_start: 0x1001_1000,
    flash_limit: 2 * 1024 * 1024,
};

#[derive(Debug, PartialEq)]
struct Usage {
    flash: u64,
    ram: u64,
}

/// Adds up the sections that `arm-none-eabi-size -A -d` lists for `image`.
fn measure(image: &Image, size_output: &str) -> Result<Usage, String> {
    let mut usage = Usage { flash: 0, ram: 0 };

    // Every section name starts with a dot. The title, heading and total lines do not.
    for line in size_output.lines().filter(|line| line.starts_with('.')) {
        let unreadable = || format!("Cannot read section size from '{line}'");
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [name, size, address] = fields[..] else {
            return Err(unreadable());
        };
        let size: u64 = size.parse().map_err(|_| unreadable())?;
        let address: u64 = address.parse().map_err(|_| unreadable())?;

        if address >= RAM_START {
            usage.ram += size;
            // Sections with starting values are also stored in flash, and copied to RAM at start-up.
            if !name.starts_with(".bss") && !name.starts_with(".uninit") {
                usage.flash += size;
            }
        } else if address >= image.flash_start {
            usage.flash += size;
        }
        // Anything else is boot2, or debug information that is not on the device.
    }

    if usage.flash == 0 || usage.ram == 0 {
        return Err(format!("No firmware sections found for {}", image.package));
    }
    Ok(usage)
}

fn check(image: &Image, usage: &Usage, baseline_ram: u64) -> Result<(), String> {
    let mut problems = Vec::new();

    if usage.flash > image.flash_limit {
        problems.push(format!(
            "{} uses {} bytes of flash, over its limit of {}",
            image.package, usage.flash, image.flash_limit
        ));
    }
    if usage.ram * 100 > baseline_ram * (100 + MAX_RAM_GROWTH_PERCENT) {
        problems.push(format!(
            "{} uses {} bytes of static RAM, over {MAX_RAM_GROWTH_PERCENT}% more than its baseline of {baseline_ram}. \
             If this is intended, run 'cargo xtask size --update'",
            image.package, usage.ram
        ));
    }

    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

/// Splits a baseline file into its entries, leaving out comments and blank lines.
fn baseline_entries(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
}

fn is_entry_for(line: &str, package: &str) -> bool {
    line.split_whitespace().next() == Some(package)
}

fn baseline_ram(text: &str, package: &str) -> Result<u64, String> {
    let mut entries = baseline_entries(text).filter(|line| is_entry_for(line, package));
    let line = entries
        .next()
        .ok_or_else(|| format!("{BASELINE_PATH} has no entry for {package}"))?;
    if entries.next().is_some() {
        return Err(format!(
            "{BASELINE_PATH} has more than one entry for {package}"
        ));
    }

    let mut values = line.split_whitespace().skip(1);
    match (values.next().map(str::parse), values.next()) {
        (Some(Ok(ram)), None) => Ok(ram),
        _ => Err(format!("Cannot read '{line}' in {BASELINE_PATH}")),
    }
}

/// Returns the baseline file with the entry for `package` replaced or added.
fn update_baseline(text: &str, package: &str, ram: u64) -> String {
    let new_entry = format!("{package} {ram}");
    let mut entries: Vec<&str> = baseline_entries(text).collect();
    match entries.iter().position(|line| is_entry_for(line, package)) {
        Some(index) => entries[index] = &new_entry,
        None => entries.push(&new_entry),
    }
    format!("{BASELINE_HEADER}{}\n", entries.join("\n"))
}

fn measure_built_image(image: &Image) -> Result<Usage, String> {
    let elf_path = format!("target/thumbv6m-none-eabi/release/{}", image.package);
    if !Path::new(&elf_path).exists() {
        return Err(format!(
            "ELF binary not found at {elf_path}. Build the project first using 'cargo xtask build'."
        ));
    }

    let output = Command::new("arm-none-eabi-size")
        .args(["-A", "-d", &elf_path])
        .output()
        .map_err(|e| {
            format!(
                "Failed to run arm-none-eabi-size: {e}. Make sure arm-none-eabi-size is installed."
            )
        })?;
    if !output.status.success() {
        return Err(format!(
            "Failed to read the size of {elf_path}:\n{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    measure(image, &String::from_utf8_lossy(&output.stdout))
}

/// Checks each image, or records its static RAM as the new baseline when `update` is set.
pub fn run(images: &[Image], update: bool) -> Result<(), String> {
    let mut baseline = match fs::read_to_string(BASELINE_PATH) {
        Ok(text) => text,
        Err(e) if update && e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("Failed to read {BASELINE_PATH}: {e}")),
    };

    let mut problems = Vec::new();
    for image in images {
        let usage = measure_built_image(image)?;
        println!(
            "{}: {} of {} bytes of flash, {} bytes of static RAM",
            image.package, usage.flash, image.flash_limit, usage.ram
        );

        if update {
            baseline = update_baseline(&baseline, image.package, usage.ram);
        }
        let result = baseline_ram(&baseline, image.package)
            .and_then(|baseline| check(image, &usage, baseline));
        if let Err(problem) = result {
            problems.push(problem);
        }
    }

    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    if update {
        fs::write(BASELINE_PATH, baseline)
            .map_err(|e| format!("Failed to write {BASELINE_PATH}: {e}"))?;
        println!("✓ Updated {BASELINE_PATH}");
    } else {
        println!("✓ Firmware size is within its limits");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOOTLOADER_OUTPUT: &str = "\
target/thumbv6m-none-eabi/release/smartcoaster-bootloader  :
section              size        addr
.vector_table         192   268435712
.text               51660   268435904
.rodata              4180   268487568
.data                 244   536870912
.gnu.sgstubs            0   268492000
.bss                11800   536871168
.uninit              1024   536882968
.boot2                256   268435456
.defmt                 73           0
.debug_info        900000           0
.comment              140           0
Total             2090925


";

    const APPLICATION_OUTPUT: &str = "\
target/thumbv6m-none-eabi/release/smartcoaster-application  :
section              size        addr
.vector_table         192   268505088
.text              167192   268505280
.rodata             42548   268672472
.data                 324   536870912
.gnu.sgstubs            0   268715360
.boot2                256   268715360
.bss                31172   536871264
.uninit              1024   536902436
.defmt                151           0
Total             5939262
";

    fn usage(flash: u64, ram: u64) -> Usage {
        Usage { flash, ram }
    }

    #[test]
    fn bootloader_usage_leaves_out_boot2_and_debug_sections() {
        assert_eq!(
            measure(&BOOTLOADER, BOOTLOADER_OUTPUT),
            Ok(usage(192 + 51660 + 4180 + 244, 244 + 11800 + 1024))
        );
    }

    #[test]
    fn application_usage_counts_data_in_flash_and_ram() {
        assert_eq!(
            measure(&APPLICATION, APPLICATION_OUTPUT),
            Ok(usage(192 + 167192 + 42548 + 324 + 256, 324 + 31172 + 1024))
        );
    }

    #[test]
    fn output_without_firmware_sections_is_an_error() {
        assert!(measure(&BOOTLOADER, "").is_err());
        assert!(
            measure(
                &BOOTLOADER,
                "section size addr\n.comment 140 0\nTotal 140\n"
            )
            .is_err()
        );
    }

    #[test]
    fn unreadable_section_is_an_error() {
        assert!(measure(&BOOTLOADER, ".text lots 268435904\n").is_err());
        assert!(measure(&BOOTLOADER, ".text 10\n").is_err());
    }

    #[test]
    fn flash_may_reach_its_limit_but_not_pass_it() {
        for (image, limit) in [(BOOTLOADER, 65_280), (APPLICATION, 2_097_152)] {
            assert_eq!(check(&image, &usage(limit, 100), 100), Ok(()));
            let error = check(&image, &usage(limit + 1, 100), 100).unwrap_err();
            assert!(error.contains("flash"), "{error}");
        }
    }

    #[test]
    fn ram_may_grow_by_ten_percent_but_no_more() {
        assert_eq!(check(&APPLICATION, &usage(1, 1100), 1000), Ok(()));
        assert_eq!(check(&APPLICATION, &usage(1, 500), 1000), Ok(()));
        let error = check(&APPLICATION, &usage(1, 1101), 1000).unwrap_err();
        assert!(error.contains("RAM"), "{error}");
        // 10% of 1005 is 100.5 bytes, so 1105 fits and 1106 does not.
        assert_eq!(check(&APPLICATION, &usage(1, 1105), 1005), Ok(()));
        assert!(check(&APPLICATION, &usage(1, 1106), 1005).is_err());
    }

    #[test]
    fn both_problems_are_reported_together() {
        let error = check(&BOOTLOADER, &usage(65_281, 111), 100).unwrap_err();
        assert!(error.contains("flash") && error.contains("RAM"), "{error}");
    }

    #[test]
    fn baseline_is_read_by_package() {
        let text = "# comment\n\nsmartcoaster-bootloader 13068\nsmartcoaster-application 32520\n";
        assert_eq!(baseline_ram(text, "smartcoaster-application"), Ok(32520));
        assert_eq!(baseline_ram(text, "smartcoaster-bootloader"), Ok(13068));
    }

    #[test]
    fn missing_or_damaged_baseline_is_an_error() {
        for text in [
            "",
            "# smartcoaster-bootloader 13068\n",
            "smartcoaster-bootloader\n",
            "smartcoaster-bootloader many\n",
            "smartcoaster-bootloader 1 2\n",
            "smartcoaster-bootloader 1\nsmartcoaster-bootloader 2\n",
        ] {
            assert!(
                baseline_ram(text, "smartcoaster-bootloader").is_err(),
                "{text:?}"
            );
        }
    }

    #[test]
    fn updating_one_package_keeps_the_other() {
        let text = format!(
            "{BASELINE_HEADER}smartcoaster-bootloader 13068\nsmartcoaster-application 32520\n"
        );
        let updated = update_baseline(&text, "smartcoaster-bootloader", 14000);
        assert_eq!(baseline_ram(&updated, "smartcoaster-bootloader"), Ok(14000));
        assert_eq!(
            baseline_ram(&updated, "smartcoaster-application"),
            Ok(32520)
        );
        assert!(updated.starts_with(BASELINE_HEADER));
        assert_eq!(updated.lines().count(), text.lines().count());
    }

    #[test]
    fn updating_an_empty_baseline_creates_it() {
        let updated = update_baseline("", "smartcoaster-bootloader", 14000);
        assert_eq!(
            updated,
            format!("{BASELINE_HEADER}smartcoaster-bootloader 14000\n")
        );
    }
}
