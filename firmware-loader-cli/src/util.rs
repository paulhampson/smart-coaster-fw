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

use log::LevelFilter;
use std::fs;
use std::io::{Error as IoError, ErrorKind, Result as IoResult};

pub(crate) fn parse_log_level() -> LevelFilter {
    std::env::args()
        .position(|arg| arg == "--log-level")
        .and_then(|i| std::env::args().nth(i + 1))
        .as_deref()
        .map(|level_str| match level_str.to_uppercase().as_str() {
            "TRACE" => LevelFilter::Trace,
            "DEBUG" => LevelFilter::Debug,
            "INFO" => LevelFilter::Info,
            "WARN" => LevelFilter::Warn,
            "ERROR" => LevelFilter::Error,
            _ => LevelFilter::Info,
        })
        .unwrap_or(LevelFilter::Info)
}

pub(crate) fn extract_firmware_file_path(args: &[String]) -> IoResult<String> {
    // Find the last argument that doesn't start with '--'
    args.iter()
        .rfind(|arg| !arg.starts_with("--"))
        .and_then(|arg| {
            // Make sure it's not a value for another flag
            let prev_idx = args.iter().position(|a| a == arg)?;
            if prev_idx > 0 {
                let prev = &args[prev_idx - 1];
                if prev == "--log-level" || prev == "--port" {
                    return Some(arg.clone());
                }
            }
            Some(arg.clone())
        })
        .ok_or_else(|| IoError::new(ErrorKind::InvalidInput, "No firmware file path provided"))
}

/// The port given with `--port`, even if the computer does not list it, or else the first one listed.
pub(crate) fn choose_port(args: &[String], listed: &[String]) -> IoResult<String> {
    args.iter()
        .position(|arg| arg == "--port")
        .and_then(|i| args.get(i + 1))
        .or(listed.first())
        .cloned()
        .ok_or_else(|| IoError::new(ErrorKind::NotFound, "No serial ports found!"))
}

pub(crate) fn read_binary_file(path: &str) -> IoResult<Vec<u8>> {
    fs::read(path).map_err(|e| {
        IoError::new(
            ErrorKind::Other,
            format!("Failed to read firmware file: {}", e),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::choose_port;
    use smartcoaster_test_macros::req;
    use std::io::ErrorKind;

    fn args(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| arg.to_string()).collect()
    }

    #[test]
    #[req("HOST-02")]
    fn uses_the_given_port_whether_or_not_it_is_listed() {
        let given = args(&["tool", "--port", "B", "file"]);
        for listed in [&[][..], &["A"], &["A", "B"]] {
            assert_eq!(choose_port(&given, &args(listed)).unwrap(), "B");
        }
    }

    #[test]
    #[req("HOST-02")]
    fn uses_the_first_listed_port_if_none_is_given() {
        let port = choose_port(&args(&["tool", "file"]), &args(&["A", "B"]));
        assert_eq!(port.unwrap(), "A");
    }

    #[test]
    #[req("HOST-02")]
    fn needs_a_port() {
        let error = choose_port(&args(&["tool", "file"]), &[]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::NotFound);
        assert_eq!(error.to_string(), "No serial ports found!");
    }
}
