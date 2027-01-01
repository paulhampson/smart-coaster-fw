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

//! Keeps what happened in a run, in files.

use crate::device::{Kind, LogLine};
use crate::runner::Outcome;
use crate::screen_png::to_png;
use std::fmt::{Display, Write as _};
use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The folder of one run.
pub struct Evidence {
    folder: PathBuf,
}

/// The files of one test.
pub struct TestFiles {
    folder: PathBuf,
    log: File,
    commands: File,
}

fn failed(path: &Path) -> impl FnOnce(std::io::Error) -> String + '_ {
    move |e| format!("cannot write {}: {e}", path.display())
}

impl Evidence {
    /// Makes the folder. Refuses one with files in it, and never deletes any.
    pub fn create(folder: &Path) -> Result<Self, String> {
        fs::create_dir_all(folder).map_err(failed(folder))?;
        let mut files = fs::read_dir(folder).map_err(failed(folder))?;
        if files.next().is_some() {
            return Err(format!("{} has files in it", folder.display()));
        }
        Ok(Self {
            folder: folder.into(),
        })
    }

    pub fn test(&self, id: &str) -> Result<TestFiles, String> {
        let folder = self.folder.join(id);
        fs::create_dir_all(&folder).map_err(failed(&folder))?;
        let file = |name| {
            let path = folder.join(name);
            File::create(&path).map_err(failed(&path))
        };
        Ok(TestFiles {
            log: file("log.txt")?,
            commands: file("commands.txt")?,
            folder,
        })
    }

    /// Writes the results as a JUnit file, which many tools can show.
    pub fn finish(
        &self,
        outcomes: &[Outcome],
        properties: &[(&str, String)],
    ) -> Result<(), String> {
        let failures = outcomes.iter().filter(|o| !o.passed()).count();
        let time: Duration = outcomes.iter().map(|o| o.time).sum();
        let mut xml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <testsuite name=\"on-target\" tests=\"{}\" failures=\"{failures}\" time=\"{:.3}\">\n  <properties>\n",
            outcomes.len(),
            time.as_secs_f64()
        );
        // Writing to a string cannot fail
        for (name, value) in properties {
            let (name, value) = (escape(name), escape(value));
            let _ = writeln!(xml, "    <property name=\"{name}\" value=\"{value}\"/>");
        }
        xml.push_str("  </properties>\n");
        for outcome in outcomes {
            let name = escape(&format!("{} {}", outcome.id, outcome.name));
            let time = outcome.time.as_secs_f64();
            let _ = write!(
                xml,
                "  <testcase classname=\"on-target\" name=\"{name}\" time=\"{time:.3}\""
            );
            if outcome.passed() && outcome.notes.is_empty() {
                xml.push_str("/>\n");
                continue;
            }
            xml.push_str(">\n");
            if !outcome.passed() {
                let problems = escape(&outcome.problems.join("\n"));
                let _ = writeln!(xml, "    <failure>{problems}</failure>");
            }
            if !outcome.notes.is_empty() {
                let notes = escape(&outcome.notes.join("\n"));
                let _ = writeln!(xml, "    <system-out>{notes}</system-out>");
            }
            xml.push_str("  </testcase>\n");
        }
        xml.push_str("</testsuite>\n");
        let path = self.folder.join("junit.xml");
        fs::write(&path, xml).map_err(failed(&path))
    }
}

impl TestFiles {
    pub fn log(&mut self, line: &LogLine) -> Result<(), String> {
        let level = match line.kind {
            Kind::Message => "",
            Kind::Error => "ERROR ",
            Kind::Fault => "FAULT ",
        };
        writeln!(self.log, "{level}{}", line.text).map_err(failed(&self.folder.join("log.txt")))
    }

    /// One line sent (`>`) or received (`<`).
    pub fn command(
        &mut self,
        time: Duration,
        direction: char,
        text: impl Display,
    ) -> Result<(), String> {
        let time = time.as_secs_f64();
        writeln!(self.commands, "{time:.3} {direction} {text}")
            .map_err(failed(&self.folder.join("commands.txt")))
    }

    pub fn screen(&self, name: &str, screen: &[u8]) -> Result<(), String> {
        self.png(name, &to_png(screen))
    }

    pub fn png(&self, name: &str, png: &[u8]) -> Result<(), String> {
        let path = self.folder.join(format!("{name}.png"));
        fs::write(&path, png).map_err(failed(&path))
    }
}

fn escape(text: &str) -> String {
    let mut escaped = String::new();
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            // XML has no way to write other control characters
            c if c.is_control() && !matches!(c, '\n' | '\t') => escaped.push('?'),
            c => escaped.push(c),
        }
    }
    escaped
}
