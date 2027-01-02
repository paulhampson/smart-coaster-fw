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

//! The tests of updates pass on a pretend coaster that does everything right, and notice each thing that is wrong.

mod common;

use common::new_folder;
use common::stored::{Stored, updated};
use smartcoaster_on_target::device::{Device, Image, Kind, LogLine, Screen, UsbPort};
use smartcoaster_on_target::evidence::Evidence;
use smartcoaster_on_target::reference::Reference;
use smartcoaster_on_target::release::Release;
use smartcoaster_on_target::runner::{Outcome, run};
use smartcoaster_on_target::stored::before_the_update;
use smartcoaster_on_target::suite;
use smartcoaster_on_target::tool::{Announced, ToolResult};
use smartcoaster_on_target::update::{ACTIVE, Images, Installed, STATE, STATE_SIZE, Updates};
use std::time::Duration;

macro_rules! golden {
    ($name:literal) => {
        include_bytes!(concat!(
            "../../smartcoaster-core/tests/golden/",
            $name,
            ".png"
        ))
    };
}

const OLD: &[u8] = b"the application of the release before";
const STEPS: usize = 1024;
/// How long the bootloader takes
const TRANSFER: Duration = Duration::from_secs(42);
const INSTALLATION: Duration = Duration::from_secs(55);
const START: Duration = Duration::from_millis(600);
const HOLD: Duration = Duration::from_millis(2000);
/// The bootloader of v2026.1.0 needs a longer one (DR-0043)
const PREVIOUS_HOLD: Duration = Duration::from_millis(4560);
/// From the end of the hold until the computer has the serial port
const PORT: Duration = Duration::from_millis(600);
/// The last item of Device & System with no update mode
const BACK_ITEM: usize = 10;

/// What the coaster and the tool do. The default is what they should do.
struct Behaviour {
    previous_starts: bool,
    /// How long the button must be held with the bootloader of the release before
    previous_hold: Duration,
    port_appears: bool,
    /// Update mode starts, and nothing can be sent
    transfer_works: bool,
    /// The same, once an earlier transfer was cut off by a reset, or by the end of the tool
    works_after_reset: bool,
    works_after_lost_tool: bool,
    refuses_too_large: bool,
    asks_for_chunk: bool,
    refuses_wrong_hash: bool,
    /// What the tool prints when the coaster refuses
    too_large: &'static str,
    wrong_hash: &'static str,
    /// The byte at this place is wrong after an installation
    wrong_byte: Option<usize>,
    /// A refused or interrupted image is installed in part
    damages_installed: bool,
    stored: Stored,
    brightness: &'static [u8],
    hides_update_mode: bool,
    /// The application takes no input for this long after it has started
    loses_input: Duration,
    /// The bootloader starts again after a reset
    forgets_progress: bool,
    installation: Duration,
    /// The new application starts after an installation that was cut off
    starts_after_resets: bool,
    fixture_runs: bool,
    fixture_counts: bool,
    rolls_back: bool,
    /// The second start after the rollback is right too
    stays_rolled_back: bool,
}

impl Default for Behaviour {
    fn default() -> Self {
        Self {
            previous_starts: true,
            previous_hold: PREVIOUS_HOLD,
            port_appears: true,
            transfer_works: true,
            works_after_reset: true,
            works_after_lost_tool: true,
            refuses_too_large: true,
            asks_for_chunk: false,
            refuses_wrong_hash: true,
            too_large: "Error: The firmware file is too large. The coaster has room for 2 MB.",
            wrong_hash: "Error: The coaster rejected the firmware because it arrived damaged. It keeps its old firmware.",
            wrong_byte: None,
            damages_installed: false,
            stored: Stored::Everything,
            brightness: golden!("menu/device-led-brightness-high"),
            hides_update_mode: true,
            loses_input: Duration::ZERO,
            forgets_progress: false,
            installation: INSTALLATION,
            starts_after_resets: true,
            fixture_runs: true,
            fixture_counts: true,
            rolls_back: true,
            stays_rolled_back: true,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Waiting,
    Menu(usize),
    DeviceMenu(usize),
}

#[derive(Clone, PartialEq)]
enum Runs {
    /// What is installed
    Application,
    UpdateMode,
    /// Since this time, with this many steps done before
    Installing(Vec<u8>, Duration, usize),
}

struct Transfer {
    image: Vec<u8>,
    announced: Announced,
    started: Duration,
    chunks_logged: usize,
}

struct Pretend {
    does: Behaviour,
    images: Images,
    time: Duration,
    /// When the application, or the bootloader, started
    started: Duration,
    installed: Vec<u8>,
    has_previous_bootloader: bool,
    runs: Runs,
    shown: Shown,
    transfer: Option<Transfer>,
    /// What the tool has to say
    result: Option<ToolResult>,
    was_cut_off: bool,
    tool_was_lost: bool,
    resets_of_installation: usize,
    rollbacks: usize,
    stored: Option<(u32, Vec<u8>)>,
    button_held: bool,
    recoveries: usize,
    count: u32,
    /// The size of each image that was sent
    sent: Vec<usize>,
}

fn pixels(png: &'static [u8]) -> Vec<u8> {
    let rows = Reference::WHOLE;
    Reference {
        name: "",
        png,
        rows,
    }
    .screen()
}

impl Pretend {
    fn new(does: Behaviour) -> Self {
        let images = Images {
            application: (0..30_000u32).map(|i| (i % 251) as u8).collect(),
            never_confirms: vec![0xAB; 300],
        };
        Self {
            does,
            installed: images.application.clone(),
            has_previous_bootloader: false,
            images,
            time: Duration::ZERO,
            started: Duration::ZERO,
            runs: Runs::Application,
            shown: Shown::Waiting,
            transfer: None,
            result: None,
            was_cut_off: false,
            tool_was_lost: false,
            resets_of_installation: 0,
            rollbacks: 0,
            stored: None,
            button_held: false,
            recoveries: 0,
            count: 0,
            sent: Vec::new(),
        }
    }

    fn since_start(&self) -> Duration {
        self.time - self.started
    }

    fn hold(&self) -> Duration {
        if self.has_previous_bootloader {
            self.does.previous_hold
        } else {
            HOLD
        }
    }

    fn steps(&self, since: Duration, before: usize) -> usize {
        let part = (self.time - since).as_secs_f64() / self.does.installation.as_secs_f64();
        before + (part * STEPS as f64) as usize
    }

    /// What has happened by now.
    fn update(&mut self) {
        if let Some(transfer) = &self.transfer
            && self.result.is_none()
        {
            let elapsed = self.time - transfer.started;
            let second = Duration::from_secs(1);
            let refused = |message: &str, asked_for_chunk| ToolResult {
                succeeded: false,
                message: message.into(),
                asked_for_chunk,
            };
            let done = ToolResult {
                succeeded: true,
                message: "Firmware transfer completed - please wait".into(),
                asked_for_chunk: true,
            };
            let works = self.does.transfer_works
                && (!self.was_cut_off || self.does.works_after_reset)
                && (!self.tool_was_lost || self.does.works_after_lost_tool);
            if !works {
                self.result = Some(refused("Error: No answer from the coaster", false));
            } else if transfer.announced == Announced::TooLarge && self.does.refuses_too_large {
                if elapsed >= second {
                    self.result = Some(refused(self.does.too_large, self.does.asks_for_chunk));
                }
            } else if elapsed >= TRANSFER {
                if transfer.announced == Announced::WrongHash && self.does.refuses_wrong_hash {
                    self.result = Some(refused(self.does.wrong_hash, true));
                    if self.does.damages_installed {
                        self.installed[100] ^= 1;
                    }
                    self.runs = Runs::Application;
                    self.started = self.time;
                } else {
                    self.result = Some(done);
                    self.runs = Runs::Installing(transfer.image.clone(), self.time, 0);
                }
            }
        }
        if let Runs::Installing(image, since, before) = &self.runs
            && self.steps(*since, *before) >= STEPS
        {
            self.installed = image.clone();
            if let Some(place) = self.does.wrong_byte {
                self.installed[place] ^= 1;
            }
            self.runs = Runs::Application;
            self.started = self.time;
            self.shown = Shown::Waiting;
        }
    }

    fn reset(&mut self) {
        self.update();
        if let Some(transfer) = self.transfer.take()
            && self.result.is_none()
        {
            self.was_cut_off = true;
            if self.does.damages_installed && transfer.announced == Announced::Right {
                self.installed[100] ^= 1;
            }
        }
        self.result = None;
        self.shown = Shown::Waiting;
        self.button_held = false;
        self.started = self.time;
        match &self.runs {
            Runs::Installing(image, since, before) => {
                let steps = if self.does.forgets_progress {
                    0
                } else {
                    self.steps(*since, *before)
                };
                self.runs = Runs::Installing(image.clone(), self.time, steps);
                self.resets_of_installation += 1;
            }
            _ => {
                self.runs = Runs::Application;
                if self.installed == self.images.never_confirms && self.does.rolls_back {
                    self.installed = self.images.application.clone();
                    self.rollbacks = 1;
                } else if self.rollbacks == 1 && !self.does.stays_rolled_back {
                    self.installed[7] ^= 1;
                }
            }
        }
    }

    fn application_runs(&self) -> bool {
        let is_right = self.installed != self.images.never_confirms
            && (self.resets_of_installation == 0 || self.does.starts_after_resets);
        self.runs == Runs::Application && is_right && self.since_start() >= START
    }

    fn loses_input(&self) -> bool {
        self.since_start() < START + self.does.loses_input
    }
}

impl Device for Pretend {
    fn start(&mut self) -> Result<(), String> {
        self.reset();
        (self.time, self.started) = (Duration::ZERO, Duration::ZERO);
        Ok(())
    }

    fn restart(&mut self) -> Result<(), String> {
        self.reset();
        Ok(())
    }

    fn start_with_button_pressed(&mut self) -> Result<(), String> {
        self.start()?;
        self.button_held = true;
        Ok(())
    }

    fn time(&self) -> Duration {
        self.time
    }

    fn pause(&mut self, time: Duration) -> Result<(), String> {
        self.time += time;
        if self.button_held && self.since_start() >= self.hold() && self.runs == Runs::Application {
            self.runs = Runs::UpdateMode;
        }
        self.update();
        Ok(())
    }

    fn send(&mut self, command: &str) -> Result<Vec<String>, String> {
        panic!("a release takes no command: {command}")
    }

    fn press_button(&mut self) -> Result<(), String> {
        if self.loses_input() {
            return Ok(());
        }
        self.shown = match self.shown {
            Shown::Waiting => Shown::Menu(0),
            Shown::Menu(1) => Shown::DeviceMenu(0),
            other => other,
        };
        Ok(())
    }

    fn release_button(&mut self) -> Result<(), String> {
        self.button_held = false;
        Ok(())
    }

    fn expect_restart(&mut self) {}

    fn turn(&mut self, _: bool) -> Result<(), String> {
        if self.loses_input() {
            return Ok(());
        }
        self.shown = match self.shown {
            Shown::Menu(item) => Shown::Menu(item + 1),
            Shown::DeviceMenu(item) => Shown::DeviceMenu(item + 1),
            other => other,
        };
        Ok(())
    }

    fn screen(&mut self) -> Result<Option<Screen>, String> {
        if !self.application_runs() || self.installed == OLD {
            return Ok(None);
        }
        let pixels = match self.shown {
            Shown::Waiting => suite::WAITING.screen(),
            Shown::Menu(0) => pixels(golden!("menu/settings-drink-monitoring")),
            Shown::Menu(_) => pixels(golden!("menu/settings-device-and-system")),
            Shown::DeviceMenu(0) => pixels(self.does.brightness),
            Shown::DeviceMenu(BACK_ITEM) if self.does.hides_update_mode => {
                pixels(golden!("menu/device-back-old-bootloader"))
            }
            Shown::DeviceMenu(BACK_ITEM) => pixels(golden!("menu/device-update-mode")),
            Shown::DeviceMenu(_) => common::BLANK.to_vec(),
        };
        let is_on = true;
        Ok(Some(Screen { pixels, is_on }))
    }

    fn bootloader_screen_memory(&mut self) -> Result<Vec<u8>, String> {
        Err("no test of updates looks at the bootloader's screen".into())
    }

    fn usb_ports(&mut self) -> Result<Vec<UsbPort>, String> {
        let is_ready = self.since_start() >= self.hold() + PORT;
        let is_there = self.runs == Runs::UpdateMode && is_ready && self.does.port_appears;
        let port = is_there.then(|| UsbPort {
            id: (0x1209, 0x4004),
            name: "/dev/ttyACM0".into(),
            ..Default::default()
        });
        Ok(port.into_iter().collect())
    }

    fn open_usb_port(&mut self, _: &str) -> Result<(), String> {
        Ok(())
    }

    fn log(&mut self) -> Vec<LogLine> {
        let Some(transfer) = &mut self.transfer else {
            return Vec::new();
        };
        let part = (self.time - transfer.started).as_secs_f64() / TRANSFER.as_secs_f64();
        let chunks = (part.min(1.0) * transfer.image.len().div_ceil(256) as f64) as usize;
        let new = chunks - transfer.chunks_logged;
        transfer.chunks_logged = chunks;
        let line = LogLine {
            kind: Kind::Message,
            text: "INFO bootloader 9.1 Valid chunk data length: 256".into(),
        };
        vec![line; new]
    }

    fn has_logged(&self, image: Image) -> bool {
        match image {
            Image::Bootloader => true,
            Image::Application => self.application_runs() && self.installed != OLD,
        }
    }

    fn release(&self) -> Option<&Release> {
        None
    }

    fn updates(&mut self) -> Result<&mut dyn Updates, String> {
        Ok(self)
    }
}

impl Updates for Pretend {
    fn install(&mut self, what: Installed, data: Option<(u32, Vec<u8>)>) -> Result<(), String> {
        self.installed = OLD.to_vec();
        self.has_previous_bootloader = what == Installed::PreviousRelease;
        self.stored = data;
        Ok(())
    }

    fn recover(&mut self) -> Result<(), String> {
        *self = Self {
            recoveries: self.recoveries + 1,
            time: self.time,
            sent: self.sent.clone(),
            ..Self::new(Behaviour::default())
        };
        Ok(())
    }

    fn images(&self) -> &Images {
        &self.images
    }

    fn restart_and_read(&mut self, parts: &[(u32, usize)]) -> Result<Vec<Vec<u8>>, String> {
        self.reset();
        let parts = parts.iter().map(|&(address, size)| match address {
            STATE => {
                assert_eq!(size, STATE_SIZE);
                let mut state = vec![0xFF; size];
                state[0] = 0xD0;
                if let Runs::Installing(_, _, steps) = self.runs {
                    state[0] = 0xF0;
                    state[2..2 + steps].fill(0);
                }
                state
            }
            ACTIVE => self.installed[..size.min(self.installed.len())].to_vec(),
            _ => {
                assert_eq!(self.stored, Some(before_the_update()));
                let parts = updated(self.does.stored);
                let index = usize::from(address != 0x10DF_6000);
                parts[index].clone()
            }
        });
        Ok(parts.collect())
    }

    fn previous_application_runs(&mut self) -> Result<bool, String> {
        Ok(self.installed == OLD && self.does.previous_starts && self.application_runs())
    }

    fn never_confirms_count(&mut self) -> Result<Option<u32>, String> {
        let is_installed = self.installed == self.images.never_confirms;
        let runs = self.runs == Runs::Application && is_installed && self.does.fixture_runs;
        self.count += u32::from(self.does.fixture_counts);
        Ok(runs.then_some(self.count))
    }

    fn start_tool(&mut self, port: &str, image: &[u8], announced: Announced) -> Result<(), String> {
        assert_eq!(port, "/dev/ttyACM0");
        assert!(self.runs == Runs::UpdateMode, "nothing would answer");
        self.sent.push(image.len());
        self.result = None;
        self.transfer = Some(Transfer {
            image: image.into(),
            announced,
            started: self.time,
            chunks_logged: 0,
        });
        Ok(())
    }

    fn tool_result(&mut self) -> Result<Option<ToolResult>, String> {
        Ok(self.result.clone())
    }

    fn stop_tool(&mut self) {
        if self.result.is_none() && self.transfer.take().is_some() {
            self.tool_was_lost = true;
        }
    }
}

fn run_on(name: &str, id: &str, does: Behaviour) -> (Outcome, Pretend) {
    let test = suite::TESTS.iter().find(|test| test.id == id).unwrap();
    let evidence = Evidence::create(&new_folder(&format!("{id}-{name}"))).unwrap();
    let mut coaster = Pretend::new(does);
    let tests = std::slice::from_ref(test);
    let mut outcomes = run(tests, &mut coaster, &evidence, &mut |_| {});
    (outcomes.remove(0), coaster)
}

/// Runs the test on a coaster that does this wrong, and compares the start of the first problem.
#[track_caller]
fn check(id: &str, cases: Vec<(&str, Behaviour, &str)>) {
    for (name, does, expected) in cases {
        let problems = run_on(name, id, does).0.problems;
        let first = problems.first().map_or("", String::as_str);
        assert!(first.starts_with(expected), "{id} {name}: {problems:?}");
    }
}

#[test]
fn each_passes_when_all_is_right_and_recovers_the_coaster() {
    for id in ["RT-04", "RT-05", "RT-06", "RT-07", "RT-08"] {
        let (outcome, coaster) = run_on("right", id, Behaviour::default());
        assert_eq!(outcome.problems, [""; 0], "{id}");
        assert_eq!(coaster.recoveries, 1, "{id}");
    }
}

#[test]
fn an_update_from_the_previous_release_is_checked() {
    let d = Behaviour::default;
    check(
        "RT-04",
        vec![
            (
                "no-start",
                Behaviour {
                    previous_starts: false,
                    ..d()
                },
                "the application of the release before did not start within 5 s",
            ),
            (
                "no-port",
                Behaviour {
                    port_appears: false,
                    ..d()
                },
                "no serial port with USB IDs 1209:4004 within 8 s",
            ),
            (
                "hold",
                Behaviour {
                    previous_hold: Duration::from_millis(7600),
                    ..d()
                },
                "no serial port with USB IDs 1209:4004 within 8 s",
            ),
            (
                "transfer",
                Behaviour {
                    transfer_works: false,
                    ..d()
                },
                "the tool failed: Error: No answer from the coaster",
            ),
            (
                "byte",
                Behaviour {
                    wrong_byte: Some(0x123),
                    ..d()
                },
                "the installed application is wrong at 0x10011123",
            ),
            (
                "drinks",
                Behaviour {
                    stored: Stored::WithoutLastDrink,
                    ..d()
                },
                "drink 20 of 20 is not in the history",
            ),
            (
                "settings",
                Behaviour {
                    stored: Stored::WithoutSettings,
                    ..d()
                },
                "setting 1 is",
            ),
            (
                "brightness",
                Behaviour {
                    brightness: golden!("menu/device-led-brightness-medium"),
                    ..d()
                },
                "no device-led-brightness-high",
            ),
            (
                "update-mode",
                Behaviour {
                    hides_update_mode: false,
                    ..d()
                },
                "no device-back-old-bootloader",
            ),
            (
                "loses-input",
                Behaviour {
                    loses_input: Duration::from_millis(3500),
                    ..d()
                },
                "no drink-monitoring screen within 1 s",
            ),
        ],
    );
}

#[test]
fn a_damaged_or_too_large_image_must_be_refused() {
    let d = Behaviour::default;
    check(
        "RT-05",
        vec![
            (
                "accepts-large",
                Behaviour {
                    refuses_too_large: false,
                    ..d()
                },
                "the tool did not report a failure: Firmware transfer completed",
            ),
            (
                "chunk",
                Behaviour {
                    asks_for_chunk: true,
                    ..d()
                },
                "the coaster asked for a part of an image that is too large",
            ),
            (
                "large-text",
                Behaviour {
                    too_large: "Error: lost",
                    ..d()
                },
                "the tool reported another failure: Error: lost",
            ),
            (
                "accepts-damaged",
                Behaviour {
                    refuses_wrong_hash: false,
                    ..d()
                },
                "the tool did not report a failure: Firmware transfer completed",
            ),
            (
                "hash-text",
                Behaviour {
                    wrong_hash: "Error: lost",
                    ..d()
                },
                "the tool reported another failure: Error: lost",
            ),
            (
                "damages",
                Behaviour {
                    damages_installed: true,
                    ..d()
                },
                "the installed application is wrong at 0x10011064",
            ),
        ],
    );
}

#[test]
fn an_interrupted_transfer_must_change_nothing() {
    let d = Behaviour::default;
    check(
        "RT-06",
        vec![
            (
                "damages",
                Behaviour {
                    damages_installed: true,
                    ..d()
                },
                "the installed application is wrong at 0x10011064",
            ),
            (
                "after-reset",
                Behaviour {
                    works_after_reset: false,
                    ..d()
                },
                "the tool failed",
            ),
            (
                "after-tool",
                Behaviour {
                    works_after_lost_tool: false,
                    ..d()
                },
                "the tool failed",
            ),
            (
                "byte",
                Behaviour {
                    wrong_byte: Some(5),
                    ..d()
                },
                "the installed application is wrong at 0x10011005",
            ),
        ],
    );
    // Cut off, whole, cut off, whole. The third is another image than the one before, or nothing would be seen to change
    let (_, coaster) = run_on("sizes", "RT-06", d());
    assert_eq!(coaster.sent, [30_256, 30_256, 30_000, 30_000]);
}

#[test]
fn an_interrupted_installation_must_go_on() {
    let d = Behaviour::default;
    check(
        "RT-07",
        vec![
            (
                "forgets",
                Behaviour {
                    forgets_progress: true,
                    ..d()
                },
                "reset 1 did not come during the installation, or its progress was lost",
            ),
            (
                "early-end",
                Behaviour {
                    installation: Duration::from_secs(20),
                    ..d()
                },
                "the installation had ended before reset",
            ),
            (
                "no-start",
                Behaviour {
                    starts_after_resets: false,
                    ..d()
                },
                "no wait screen",
            ),
            (
                "byte",
                Behaviour {
                    wrong_byte: Some(9),
                    ..d()
                },
                "the installed application is wrong at 0x10011009",
            ),
        ],
    );
    let (outcome, _) = run_on("note", "RT-07", d());
    let note = &outcome.notes[0];
    assert!(
        note.starts_with("resets after 3%, 1") && note.ends_with("% of the installation"),
        "{note}"
    );
    assert_eq!(note.matches('%').count(), 10, "{note}");
}

#[test]
fn an_application_that_is_not_confirmed_must_be_rolled_back() {
    let d = Behaviour::default;
    check(
        "RT-08",
        vec![
            (
                "no-fixture",
                Behaviour {
                    fixture_runs: false,
                    ..d()
                },
                "the application that never confirms did not run",
            ),
            (
                "no-count",
                Behaviour {
                    fixture_counts: false,
                    ..d()
                },
                "the application that never confirms does not count",
            ),
            (
                "no-rollback",
                Behaviour {
                    rolls_back: false,
                    ..d()
                },
                "no wait screen",
            ),
            (
                "not-stable",
                Behaviour {
                    stays_rolled_back: false,
                    ..d()
                },
                "the installed application is wrong at 0x10011007",
            ),
        ],
    );
}
