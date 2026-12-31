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

//! CLI: the real command-line tool, connected to a simulated coaster by a pseudo-terminal.

#![cfg(target_os = "linux")]

use serialport::{SerialPort, TTYPort};
use smartcoaster_bootloader_sim::{Coaster, Outcome, WrongHash};
use smartcoaster_test_macros::req;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Mutex;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const OLD: &[u8] = b"old firmware";
const COMPLETED: &str =
    "Firmware transfer completed - please wait for device to load firmware and boot";
const TIME_LIMIT: Duration = Duration::from_secs(30);

/// Held while a pseudo-terminal is made and while a program is started. A program that inherited the coaster's end would
/// keep the connection open after the coaster has gone.
static STARTING: Mutex<()> = Mutex::new(());

/// An image in which neighbouring chunks differ.
fn image(length: usize) -> Vec<u8> {
    (0..length).map(|i| (i % 251) as u8).collect()
}

/// The two ends of a new pseudo-terminal. Only the second has a name.
fn pseudo_terminal() -> (TTYPort, TTYPort) {
    let _guard = STARTING.lock().unwrap_or_else(|e| e.into_inner());
    let (one, other) = TTYPort::pair().unwrap();
    // Programs do not inherit the clones, but would inherit the originals
    (
        one.try_clone_native().unwrap(),
        other.try_clone_native().unwrap(),
    )
}

/// A folder for the files of one test.
fn folder(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    fs::create_dir_all(&folder).unwrap();
    folder
}

struct Tool {
    process: Child,
    folder: PathBuf,
}

struct Finished {
    status: ExitStatus,
    stdout: String,
    stderr: String,
}

impl Tool {
    /// Starts the tool. Its output goes to files, because it would stop if it filled a pipe.
    fn start(folder: &Path, args: &[&str]) -> Self {
        let output = |name| File::create(folder.join(name)).unwrap();
        Self::start_with_output(folder, args, output("stdout"), output("stderr"))
    }

    fn start_with_output(folder: &Path, args: &[&str], stdout: File, stderr: File) -> Self {
        let _guard = STARTING.lock().unwrap_or_else(|e| e.into_inner());
        let process = Command::new(env!("CARGO_BIN_EXE_firmware-loader-cli"))
            .args(args)
            .env_remove("RUST_LOG")
            .stdin(Stdio::null())
            .stdout(stdout)
            .stderr(stderr)
            .spawn()
            .unwrap();
        Self {
            process,
            folder: folder.into(),
        }
    }

    fn finish(mut self) -> Finished {
        let started = Instant::now();
        let status = loop {
            if let Some(status) = self.process.try_wait().unwrap() {
                break status;
            }
            assert!(started.elapsed() < TIME_LIMIT, "the tool did not finish");
            thread::sleep(Duration::from_millis(5));
        };
        let read = |name| fs::read_to_string(self.folder.join(name)).unwrap_or_default();
        Finished {
            status,
            stdout: read("stdout"),
            stderr: read("stderr"),
        }
    }
}

impl Drop for Tool {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

#[derive(Clone, Copy)]
enum Behaviour {
    Normal,
    RejectsImage,
    AsksForLargeChunks,
    /// Has schema number 3, and refuses the image for a reason that the tool does not know.
    IsNewer,
    UnpluggedAfterBytes(u64),
}

/// `ReadyToDownloadResponse`, which asks for chunks of 256 bytes.
const READY: &[u8] = &[130, 1, 129, 129, 25, 1, 0];
const READY_FOR_LARGE_CHUNKS: &[u8] = &[130, 1, 129, 129, 25, 2, 0];
/// `HelloResp` from a bootloader with version 0.0.0 and schema number 2.
const HELLO_RESP: &[u8] = &[130, 1, 129, 131, 130, 0, 128, 131, 0, 0, 0, 2];
const NEWER_HELLO_RESP: &[u8] = &[130, 1, 129, 131, 130, 0, 128, 131, 0, 0, 0, 3];
const GOODBYE_FOR_UNKNOWN_REASON: &[u8] = &[130, 4, 129, 129, 130, 3, 128];

/// Changes messages from the coaster into others of the same length.
struct ChangedMessages(TTYPort, &'static [(&'static [u8], &'static [u8])]);

impl Write for ChangedMessages {
    /// The coaster writes the length of a message first, and then the whole message.
    fn write(&mut self, message: &[u8]) -> io::Result<usize> {
        let change = self.1.iter().find(|(from, _)| *from == message);
        self.0.write_all(change.map_or(message, |(_, to)| to))?;
        Ok(message.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// Runs a coaster in update mode at one end of a connection. Gives how the transfer ended, and what is in the
/// application's flash after the power has been off and on. Unless it is unplugged, its end stays open until then, so
/// that the tool can read the last message.
fn coaster(port: TTYPort, behaviour: Behaviour) -> JoinHandle<(Outcome, Vec<u8>, Option<TTYPort>)> {
    thread::spawn(move || {
        let coaster = Coaster::running(OLD);
        let to_host = port.try_clone_native().unwrap();
        let plugged_in = match behaviour {
            Behaviour::UnpluggedAfterBytes(_) => None,
            _ => Some(port.try_clone_native().unwrap()),
        };
        let outcome = match behaviour {
            Behaviour::Normal => coaster.download(port, to_host),
            Behaviour::RejectsImage => coaster.download(WrongHash::new(port), to_host),
            Behaviour::AsksForLargeChunks => coaster.download(
                port,
                ChangedMessages(to_host, &[(READY, READY_FOR_LARGE_CHUNKS)]),
            ),
            Behaviour::IsNewer => coaster.download(
                port,
                ChangedMessages(
                    to_host,
                    &[
                        (HELLO_RESP, NEWER_HELLO_RESP),
                        (READY, GOODBYE_FOR_UNKNOWN_REASON),
                    ],
                ),
            ),
            Behaviour::UnpluggedAfterBytes(count) => coaster.download(port.take(count), to_host),
        };
        (outcome, coaster.start(), plugged_in)
    })
}

struct Update {
    tool: Finished,
    outcome: Outcome,
    /// What is in the application's flash afterwards.
    flash: Vec<u8>,
}

fn update(test: &str, image: &[u8], behaviour: Behaviour, options: &[&str]) -> Update {
    let folder = folder(test);
    let file = folder.join("firmware.bin");
    fs::write(&file, image).unwrap();
    let (coaster_end, host_end) = pseudo_terminal();
    let port = host_end.name().unwrap();

    let coaster = coaster(coaster_end, behaviour);
    let mut args = options.to_vec();
    args.extend(["--port", &port, file.to_str().unwrap()]);
    let tool = Tool::start(&folder, &args).finish();
    drop(host_end);

    let (outcome, flash, _) = coaster.join().unwrap();
    Update {
        tool,
        outcome,
        flash,
    }
}

#[test]
#[req("HOST-01", "HOST-02")]
fn installs_a_firmware_file() {
    let image = image(5000);
    let update = update("installs", &image, Behaviour::Normal, &[]);

    assert!(update.tool.status.success(), "{}", update.tool.stderr);
    assert_eq!(update.outcome, Outcome::Finished);
    assert!(update.flash.starts_with(&image));
}

#[test]
#[req("HOST-04")]
fn says_that_the_transfer_completed() {
    let update = update("completed", &image(1000), Behaviour::Normal, &[]);

    assert_eq!(update.outcome, Outcome::Finished);
    assert_eq!(update.tool.status.code(), Some(0));
    let stdout = update.tool.stdout;
    assert_eq!(stdout.lines().last(), Some(COMPLETED), "{stdout}");
}

#[test]
#[req("HOST-04")]
fn reports_a_rejected_image() {
    let update = update("rejected", &image(1000), Behaviour::RejectsImage, &[]);

    assert_eq!(update.outcome, Outcome::Finished);
    assert!(update.flash.starts_with(OLD));
    assert_eq!(update.tool.status.code(), Some(1));
    let stderr = update.tool.stderr;
    assert!(
        stderr.contains("The coaster rejected the firmware because it arrived damaged. It keeps its old firmware."),
        "{stderr}"
    );
    assert!(!update.tool.stdout.contains(COMPLETED));
}

#[test]
#[req("HOST-01", "HOST-04")]
fn reports_a_coaster_that_is_unplugged() {
    let behaviour = Behaviour::UnpluggedAfterBytes(1000);
    let update = update("unplugged", &image(5000), behaviour, &[]);

    assert_eq!(update.outcome, Outcome::LinkLost);
    assert!(update.flash.starts_with(OLD));
    assert_eq!(update.tool.status.code(), Some(1));
    assert!(update.tool.stderr.contains("Serial read error"));
    assert!(!update.tool.stdout.contains(COMPLETED));
}

/// Runs an update with all output on a terminal, because the progress bar is not shown anywhere else. Gives everything
/// that was sent to the terminal.
fn terminal_output(test: &str, image: &[u8]) -> String {
    let folder = folder(test);
    let file = folder.join("firmware.bin");
    fs::write(&file, image).unwrap();
    let (coaster_end, host_end) = pseudo_terminal();
    let (mut screen, terminal) = pseudo_terminal();
    let output = File::options()
        .read(true)
        .write(true)
        .open(terminal.name().unwrap())
        .unwrap();

    let coaster = coaster(coaster_end, Behaviour::Normal);
    let port = host_end.name().unwrap();
    let args = ["--port", &port, file.to_str().unwrap()];
    let tool =
        Tool::start_with_output(&folder, &args, output.try_clone().unwrap(), output).finish();
    drop(host_end);
    assert!(tool.status.success());
    assert!(coaster.join().unwrap().1.starts_with(image));

    // The tool has finished, so all its output is waiting. `terminal` stays open, because closing it can lose output
    let mut shown = Vec::new();
    let mut buffer = [0; 1024];
    loop {
        match screen.read(&mut buffer) {
            Ok(length) => shown.extend(&buffer[..length]),
            Err(e) if e.kind() == ErrorKind::TimedOut => break,
            Err(e) => panic!("the screen could not be read: {e}"),
        }
    }
    String::from_utf8_lossy(&shown).into_owned()
}

/// The chunk counts that an update showed, as (sent, total).
fn shown_progress(test: &str, image: &[u8]) -> Vec<(u32, u32)> {
    let shown = terminal_output(test, image);
    let counts = shown.split(" chunks").filter_map(|text| {
        let (sent, total) = text.rsplit(' ').next()?.split_once('/')?;
        Some((sent.parse().ok()?, total.parse().ok()?))
    });
    counts.collect()
}

#[test]
#[req("HOST-01")]
fn shows_progress() {
    let shown = shown_progress("progress", &image(2500));

    assert!(shown.len() > 2, "{shown:?}");
    assert!(shown.iter().all(|&(_, total)| total == 10), "{shown:?}");
    assert!(shown.is_sorted(), "{shown:?}");
}

/// The bar leaves the cursor at the end of its line, so the message would otherwise be on the same line.
#[test]
#[req("HOST-04")]
fn removes_the_progress_bar_before_it_says_that_the_transfer_completed() {
    /// Goes to the start of the line and erases it.
    const ERASE_LINE: &str = "\r\x1b[2K";
    let shown = terminal_output("completed_on_terminal", &image(2500));

    let (before, _) = shown.split_once(COMPLETED).expect("no message was shown");
    assert!(before.contains(" chunks"), "no progress was shown");
    assert!(before.ends_with(ERASE_LINE), "{shown:?}");
}

/// The larger image has more steps than the tool can draw in the time.
#[test]
#[req("HOST-01")]
fn progress_reaches_the_total() {
    for (size, chunks) in [(1, 1), (1000, 4), (30_000, 118)] {
        let shown = shown_progress(&format!("progress_total_{size}"), &image(size));

        assert_eq!(shown.last(), Some(&(chunks, chunks)), "{size} bytes");
    }
}

#[test]
#[req("HOST-01")]
fn reports_an_empty_file_before_sending_anything() {
    let folder = folder("empty");
    let file = folder.join("firmware.bin");
    fs::write(&file, []).unwrap();
    let (mut coaster_end, host_end) = pseudo_terminal();
    let port = host_end.name().unwrap();
    let tool = Tool::start(&folder, &["--port", &port, file.to_str().unwrap()]).finish();

    assert_eq!(tool.status.code(), Some(1));
    assert!(
        tool.stderr.contains("The firmware file is empty."),
        "{}",
        tool.stderr
    );
    // `host_end` is still open, so anything that was sent is waiting here
    let received = coaster_end.read(&mut [0]);
    assert_eq!(received.unwrap_err().kind(), ErrorKind::TimedOut);
}

#[test]
#[req("HOST-01")]
fn reports_an_impossible_chunk_size() {
    let update = update(
        "chunk_size",
        &image(1000),
        Behaviour::AsksForLargeChunks,
        &[],
    );

    let stderr = update.tool.stderr;
    assert!(
        stderr.contains(
            "The coaster asked for chunks of 512 bytes. Only 1 to 256 bytes are supported."
        ),
        "{stderr}"
    );
    assert_eq!(update.tool.status.code(), Some(1));
    assert!(update.flash.starts_with(OLD));
}

#[test]
#[req("HOST-08")]
fn says_that_a_newer_tool_is_needed() {
    let update = update("newer", &image(1000), Behaviour::IsNewer, &[]);

    let stderr = update.tool.stderr;
    assert!(
        stderr.contains("The coaster has a newer bootloader than this tool knows. Download the latest version of the tool, and try again."),
        "{stderr}"
    );
    assert!(!stderr.contains("Session handler error"), "{stderr}");
    assert_eq!(update.tool.status.code(), Some(1));
    assert!(!update.tool.stdout.contains(COMPLETED));
    assert!(update.flash.starts_with(OLD));
}

#[test]
#[req("HOST-06")]
fn refuses_a_file_that_is_too_large_before_sending_anything() {
    let folder = folder("too_large");
    let file = folder.join("firmware.bin");
    fs::write(&file, vec![0; 2 * 1024 * 1024 + 1]).unwrap();
    let (mut coaster_end, host_end) = pseudo_terminal();
    let port = host_end.name().unwrap();
    let tool = Tool::start(&folder, &["--port", &port, file.to_str().unwrap()]).finish();

    let stderr = tool.stderr;
    assert_eq!(tool.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("The firmware file is too large. The coaster has room for 2 MB."),
        "{stderr}"
    );
    // `host_end` is still open, so anything that was sent is waiting here
    let received = coaster_end.read(&mut [0]);
    assert_eq!(received.unwrap_err().kind(), ErrorKind::TimedOut);
}

/// Takes 10 seconds, which is how long the tool waits.
#[test]
#[req("HOST-07")]
fn reports_a_coaster_that_does_not_answer() {
    let folder = folder("no_answer");
    let file = folder.join("firmware.bin");
    fs::write(&file, image(1000)).unwrap();
    let (_coaster_end, host_end) = pseudo_terminal();
    let port = host_end.name().unwrap();
    let started = Instant::now();
    let tool = Tool::start(&folder, &["--port", &port, file.to_str().unwrap()]).finish();

    assert!(
        started.elapsed() >= Duration::from_secs(10),
        "gave up early"
    );
    assert_eq!(tool.status.code(), Some(1));
    assert!(
        tool.stderr.contains(
            "The coaster did not answer. Turn it off, then turn it on again with the button held, and try again."
        ),
        "{}",
        tool.stderr
    );
}

/// No arguments come last, so that a tool with this fault fails before it could send anything to a connected coaster.
#[test]
#[req("HOST-01")]
fn needs_a_firmware_file() {
    let (_coaster_end, host_end) = pseudo_terminal();
    let port = host_end.name().unwrap();
    for args in [
        &["--port", &port, "--log-level", "info"][..],
        &["--log-level", "info"],
        &["--port", &port],
        &[],
    ] {
        let tool = Tool::start(&folder("no_file"), args).finish();

        assert_eq!(tool.status.code(), Some(1), "{args:?}");
        assert!(
            tool.stderr.contains("No firmware file path provided"),
            "{args:?}: {}",
            tool.stderr
        );
        assert!(
            !tool.stdout.contains("serial port"),
            "{args:?}: {}",
            tool.stdout
        );
    }
}

#[test]
#[req("HOST-02")]
fn reports_a_port_that_does_not_exist() {
    let folder = folder("no_such_port");
    let file = folder.join("firmware.bin");
    fs::write(&file, image(10)).unwrap();
    let args = ["--port", "/dev/no-such-port", file.to_str().unwrap()];
    let tool = Tool::start(&folder, &args).finish();

    assert_eq!(tool.status.code(), Some(1));
    assert!(tool.stderr.contains("No such file"), "{}", tool.stderr);
}

#[test]
#[req("HOST-02", "BOOT-13")]
fn shows_debug_messages_only_when_asked() {
    for (options, shown) in [
        (&[][..], false),
        (&["--log-level", "info"], false),
        (&["--log-level", "debug"], true),
        (&["--log-level", "DEBUG"], true),
    ] {
        let update = update("log_level", &image(300), Behaviour::Normal, options);
        assert!(update.tool.status.success(), "{options:?}");
        assert_eq!(
            update.tool.stderr.contains("Baud rate"),
            shown,
            "{options:?}"
        );
        let schemas = "Update protocol: coaster 2, this tool 2";
        assert_eq!(update.tool.stderr.contains(schemas), shown, "{options:?}");
    }
}
