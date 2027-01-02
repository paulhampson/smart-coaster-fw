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

//! Runs the command-line tool.

use crate::relay::Relay;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// What the coaster is told about an image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Announced {
    /// What the tool says. Nothing is between the tool and the coaster
    Right,
    /// One byte more than there is room for
    TooLarge,
    WrongHash,
}

/// How the tool ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolResult {
    pub succeeded: bool,
    /// The last line that it printed
    pub message: String,
    /// Whether the coaster asked for a part of the image. Only known if the announcement was changed
    pub asked_for_chunk: bool,
}

/// The tool while it runs. It is stopped when this is dropped.
pub struct Tool {
    child: Child,
    relay: Option<Relay>,
}

impl Tool {
    pub fn start(
        program: &Path,
        port: &str,
        image: &[u8],
        announced: Announced,
    ) -> Result<Self, String> {
        let file = image_file();
        std::fs::write(&file, image)
            .map_err(|e| format!("cannot write {}: {e}", file.display()))?;
        let relay = if announced == Announced::Right {
            None
        } else {
            let coaster = serialport::new(port, 115_200).open();
            let coaster = coaster.map_err(|e| format!("cannot open {port}: {e}"))?;
            Some(Relay::start(coaster, announced)?)
        };
        let port = match &relay {
            Some(relay) => relay.port()?,
            None => port.into(),
        };
        let child = Command::new(program)
            .args(["--port", &port])
            .arg(&file)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot run {}: {e}", program.display()))?;
        Ok(Self { child, relay })
    }

    /// Gives nothing while it runs. It prints only a few lines, so it never waits for them to be read.
    pub fn result(&mut self) -> Result<Option<ToolResult>, String> {
        let failed = |e| format!("the tool was lost: {e}");
        let Some(status) = self.child.try_wait().map_err(failed)? else {
            return Ok(None);
        };
        let mut output = String::new();
        if let Some(mut stdout) = self.child.stdout.take() {
            stdout.read_to_string(&mut output).map_err(failed)?;
        }
        if let Some(mut stderr) = self.child.stderr.take() {
            stderr.read_to_string(&mut output).map_err(failed)?;
        }
        let mut lines = output.lines().map(str::trim);
        let message = lines.rfind(|line| !line.is_empty()).unwrap_or_default();
        Ok(Some(ToolResult {
            succeeded: status.success(),
            message: message.into(),
            asked_for_chunk: self.relay.as_ref().is_some_and(Relay::asked_for_chunk),
        }))
    }
}

impl Drop for Tool {
    fn drop(&mut self) {
        // It may have ended already
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The image for the tool. Each run of the tool writes it again.
fn image_file() -> PathBuf {
    std::env::temp_dir().join(format!("smartcoaster-on-target-{}.bin", std::process::id()))
}
