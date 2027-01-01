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

//! A run erases everything that the application stores, wherever the linker script puts it.

use smartcoaster_core::storage;
use smartcoaster_on_target::real::{ERASED, SETTINGS};
use std::collections::HashMap;

const LAYOUT: &str = include_str!("../../memory_common.x");

/// A number, or a name that was given a value before.
fn value(term: &str, names: &HashMap<&str, u64>) -> u64 {
    let (digits, unit) = match term.char_indices().last() {
        Some((end, 'K' | 'k')) => (&term[..end], 1024),
        Some((end, 'M')) => (&term[..end], 1024 * 1024),
        _ => (term, 1),
    };
    let number = match digits.strip_prefix("0x") {
        Some(digits) => u64::from_str_radix(digits, 16),
        None => digits.parse(),
    };
    number.map_or_else(|_| names[term], |number| number * unit)
}

/// The values in the linker script, which only adds and subtracts.
fn layout() -> HashMap<&'static str, u64> {
    let mut names = HashMap::new();
    let code = LAYOUT.split("/*").map(|part| match part.split_once("*/") {
        Some((_, code)) => code,
        None => part,
    });
    let code: Vec<_> = code.collect();
    for line in code.iter().flat_map(|part| part.split(';')) {
        let Some((name, sum)) = line.split_once('=') else {
            assert_eq!(line.trim(), "", "not a value");
            continue;
        };
        let mut words = sum.split_whitespace();
        let mut total = value(words.next().unwrap(), &names);
        while let Some(sign) = words.next() {
            let term = value(words.next().unwrap(), &names);
            match sign {
                "+" => total += term,
                "-" => total -= term,
                _ => panic!("cannot work out {line}"),
            }
        }
        names.insert(name.trim(), total);
    }
    names
}

#[test]
fn the_application_and_the_linker_script_agree() {
    let names = layout();
    let partition = storage::layout::PARTITION;
    let start = names["_app_nvm_start"] - names["_flash_start"];
    assert_eq!(u64::from(partition.start), start);
    assert_eq!(partition.len() as u64, names["_app_nvm_total_size"]);
    for (area, size) in [
        (storage::layout::ERROR_LOG, "_error_log_size"),
        (storage::layout::CONSUMPTION_LOG, "_historical_log_size"),
        (storage::layout::FORMER_CONSUMPTION_LOG, "_former_log_size"),
        (storage::layout::SETTINGS, "_settings_storage_size"),
    ] {
        assert_eq!(area.len() as u64, names[size], "{size}");
    }
}

#[test]
fn the_bootloader_state_and_all_stored_data_are_erased() {
    let layout = layout();
    let area = |start, size| (layout[start], layout[size] as usize);
    let expected = [
        area("_bootloader_state_start", "_bootloader_state_size"),
        area("_app_nvm_start", "_app_nvm_total_size"),
    ];
    assert_eq!(ERASED, expected, "in hexadecimal: {expected:#x?}");
}

#[test]
fn only_the_settings_are_erased_before_each_test() {
    let layout = layout();
    let size = layout["_settings_storage_size"];
    let end = layout["_app_nvm_start"] + layout["_app_nvm_total_size"];
    assert_eq!(SETTINGS, (end - size, size as usize));
}
