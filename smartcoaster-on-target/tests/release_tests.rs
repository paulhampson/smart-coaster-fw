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

//! The tests of a release pass on a pretend coaster that does everything right, and notice each thing that is wrong.

mod common;

use common::{BLANK, new_folder};
use smartcoaster_on_target::device::{Device, Image, LogLine, Screen, UsbPort};
use smartcoaster_on_target::evidence::Evidence;
use smartcoaster_on_target::reference::Reference;
use smartcoaster_on_target::release::{Release, Versions};
use smartcoaster_on_target::runner::{Outcome, run};
use smartcoaster_on_target::suite;
use std::time::Duration;

const COMMIT: &str = "92e4150d0c75f104b26a91e937ae77331cb98634";

macro_rules! golden {
    ($name:literal) => {
        include_bytes!(concat!(
            "../../smartcoaster-core/tests/golden/",
            $name,
            ".png"
        ))
    };
}

const MENU: [&[u8]; 4] = [
    golden!("menu/settings-drink-monitoring"),
    golden!("menu/settings-device-and-system"),
    golden!("menu/settings-about"),
    golden!("menu/settings-exit"),
];

/// Places in the menu Device & System, which has more items than these
const UPDATE_MODE_ITEM: usize = 10;
const DEVICE_ITEMS: usize = 12;

fn device_menu(item: usize) -> Vec<u8> {
    match item {
        0 => pixels(golden!("menu/device-led-brightness-medium")),
        UPDATE_MODE_ITEM => pixels(golden!("menu/device-update-mode")),
        _ => BLANK.to_vec(),
    }
}

fn pixels(png: &'static [u8]) -> Vec<u8> {
    let reference = Reference {
        name: "",
        png,
        rows: Reference::WHOLE,
    };
    reference.screen()
}

fn millis(time: u64) -> Duration {
    Duration::from_millis(time)
}

#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Waiting,
    Menu(usize),
    About,
    DeviceMenu(usize),
    /// Whether `Yes` is highlighted
    Confirm(bool),
}

/// What the coaster does. The default is what it should do.
struct Behaviour {
    wrong_files: Vec<String>,
    /// What the About screen shows
    about: Release,
    /// How long the start of the application takes
    start: Duration,
    /// The application loses input for this long after it starts
    loses_input: Duration,
    /// The button must be held for this long
    hold: Duration,
    shows_hold_message: bool,
    /// Update mode ends by itself
    update_mode_ends: Duration,
    /// Letting go early does not start the application
    hangs_after_letting_go: bool,
    /// This item of the menu cannot be highlighted
    missing_item: Option<usize>,
    opens_at: usize,
    exit_works: bool,
    /// A fault in the log of the application after this time
    panics_at: Duration,
    port: UsbPort,
    other_port: Option<UsbPort>,
    /// After the start of update mode
    port_appears: Duration,
    /// The port of the time before is still there while the application runs
    port_stays: Duration,
    port_opens: bool,
    bootloader_logs: bool,
    menu_has_update_mode: bool,
    yes_is_first: bool,
    /// What `Yes` does
    menu_starts_update_mode: bool,
    /// The next start goes to update mode again
    request_stays: bool,
}

fn release(commit: &str) -> Release {
    Release {
        wrong_files: Vec::new(),
        commit: commit.into(),
        versions: Versions::of_this_source(),
    }
}

impl Default for Behaviour {
    fn default() -> Self {
        Self {
            wrong_files: Vec::new(),
            about: release(COMMIT),
            start: millis(600),
            loses_input: Duration::ZERO,
            hold: millis(2000),
            shows_hold_message: true,
            update_mode_ends: Duration::MAX,
            hangs_after_letting_go: false,
            missing_item: None,
            opens_at: 0,
            exit_works: true,
            panics_at: Duration::MAX,
            port: UsbPort {
                id: (0x1209, 0x4004),
                manufacturer: Some("SmartCoaster".into()),
                product: Some("SmartCoaster Bootloader".into()),
                name: "/dev/ttyACM0".into(),
            },
            other_port: None,
            port_appears: millis(600),
            port_stays: Duration::ZERO,
            port_opens: true,
            bootloader_logs: true,
            menu_has_update_mode: true,
            yes_is_first: false,
            menu_starts_update_mode: true,
            request_stays: false,
        }
    }
}

struct Pretend {
    does: Behaviour,
    expected: Release,
    /// Since the last start or restart
    time: Duration,
    /// The time before the last restart that kept it
    earlier: Duration,
    restarts: usize,
    /// Since the start, if it was pressed then
    was_pressed: bool,
    let_go: Option<Duration>,
    /// The same of every start with the button pressed
    all_let_go: Vec<Duration>,
    shown: Shown,
    /// When the application restarted into update mode
    requested: Option<Duration>,
    expects_restart: bool,
    /// Not read yet
    restarted: bool,
    update_requests: usize,
    opened: Vec<String>,
    visits: usize,
    turns: [usize; 2],
}

impl Pretend {
    fn new(does: Behaviour) -> Self {
        let mut expected = release(COMMIT);
        expected.wrong_files = does.wrong_files.clone();
        Self {
            does,
            expected,
            time: Duration::ZERO,
            earlier: Duration::ZERO,
            restarts: 0,
            was_pressed: false,
            let_go: None,
            all_let_go: Vec::new(),
            shown: Shown::Waiting,
            requested: None,
            expects_restart: false,
            restarted: false,
            update_requests: 0,
            opened: Vec::new(),
            visits: 0,
            turns: [0; 2],
        }
    }

    /// When the bootloader stops looking at the button, and whether update mode follows.
    fn choice(&self) -> (Duration, bool) {
        if !self.was_pressed {
            return (Duration::ZERO, false);
        }
        match self.let_go {
            Some(time) if time < self.does.hold => (time, false),
            _ => (self.does.hold, true),
        }
    }

    fn is_in_update_mode(&self) -> bool {
        if let Some(time) = self.requested {
            return self.time >= time + millis(300);
        }
        let (time, is_update) = self.choice();
        is_update && self.time >= time && self.time < self.does.update_mode_ends
    }

    fn loses_input(&self) -> bool {
        self.time < self.choice().0 + self.does.start + self.does.loses_input
    }

    fn application_runs(&self) -> bool {
        let (time, is_update) = self.choice();
        let starts = !is_update && !(self.was_pressed && self.does.hangs_after_letting_go);
        starts && self.requested.is_none() && self.time >= time + self.does.start
    }
}

impl Device for Pretend {
    fn start(&mut self) -> Result<(), String> {
        self.time = Duration::ZERO;
        self.earlier = Duration::ZERO;
        self.was_pressed = false;
        self.let_go = None;
        self.shown = Shown::Waiting;
        let stays = self.does.request_stays && self.requested.is_some();
        self.requested = stays.then_some(Duration::ZERO);
        Ok(())
    }

    fn restart(&mut self) -> Result<(), String> {
        let earlier = self.earlier + self.time;
        self.start()?;
        self.earlier = earlier;
        self.restarts += 1;
        Ok(())
    }

    fn start_with_button_pressed(&mut self) -> Result<(), String> {
        self.start()?;
        self.was_pressed = true;
        Ok(())
    }

    fn time(&self) -> Duration {
        self.earlier + self.time
    }

    fn pause(&mut self, time: Duration) -> Result<(), String> {
        self.time += time;
        Ok(())
    }

    fn send(&mut self, command: &str) -> Result<Vec<String>, String> {
        panic!("a release takes no command: {command}")
    }

    fn press_button(&mut self) -> Result<(), String> {
        assert!(self.application_runs());
        if self.loses_input() {
            return Ok(());
        }
        self.shown = match self.shown {
            Shown::Waiting => {
                self.visits += 1;
                Shown::Menu(self.does.opens_at)
            }
            Shown::Menu(1) => Shown::DeviceMenu(0),
            Shown::DeviceMenu(UPDATE_MODE_ITEM) if self.does.menu_has_update_mode => {
                Shown::Confirm(self.does.yes_is_first)
            }
            Shown::Confirm(true) if self.does.menu_starts_update_mode => {
                self.requested = Some(self.time);
                self.update_requests += 1;
                self.restarted = !self.expects_restart;
                self.expects_restart = false;
                Shown::Waiting
            }
            Shown::Confirm(_) => Shown::Menu(0),
            Shown::Menu(2) => Shown::About,
            Shown::Menu(3) if self.does.exit_works => Shown::Waiting,
            Shown::About => Shown::Menu(2),
            other => other,
        };
        Ok(())
    }

    fn release_button(&mut self) -> Result<(), String> {
        if self.was_pressed && self.let_go.is_none() {
            self.let_go = Some(self.time);
            self.all_let_go.push(self.time);
        }
        Ok(())
    }

    fn turn(&mut self, clockwise: bool) -> Result<(), String> {
        if self.loses_input() {
            return Ok(());
        }
        self.turns[usize::from(clockwise)] += 1;
        if let Shown::Menu(item) = self.shown {
            let next = (item + if clockwise { 1 } else { MENU.len() - 1 }) % MENU.len();
            if self.does.missing_item != Some(next) {
                self.shown = Shown::Menu(next);
            }
        }
        if let Shown::DeviceMenu(item) = self.shown {
            let step = if clockwise { 1 } else { DEVICE_ITEMS - 1 };
            self.shown = Shown::DeviceMenu((item + step) % DEVICE_ITEMS);
        }
        if let Shown::Confirm(yes) = self.shown {
            self.shown = Shown::Confirm(!yes);
        }
        Ok(())
    }

    fn expect_restart(&mut self) {
        self.expects_restart = true;
    }

    fn screen(&mut self) -> Result<Option<Screen>, String> {
        if !self.application_runs() {
            return Ok(None);
        }
        let pixels = match self.shown {
            Shown::Waiting => suite::WAITING.screen(),
            Shown::Menu(item) => pixels(MENU[item]),
            Shown::DeviceMenu(UPDATE_MODE_ITEM) if !self.does.menu_has_update_mode => {
                pixels(golden!("menu/device-back-old-bootloader"))
            }
            Shown::DeviceMenu(item) => device_menu(item),
            Shown::Confirm(false) => pixels(golden!("settings/update-mode-no")),
            Shown::Confirm(true) => pixels(golden!("settings/update-mode-yes")),
            Shown::About => self.does.about.about_screens().remove(0),
        };
        Ok(Some(Screen {
            pixels,
            is_on: true,
        }))
    }

    fn bootloader_screen_memory(&mut self) -> Result<Vec<u8>, String> {
        let (choice, _) = self.choice();
        let screen = if self.is_in_update_mode() {
            pixels(golden!("bootloader/waiting-for-firmware"))
        } else if self.was_pressed && self.time < choice && self.does.shows_hold_message {
            pixels(golden!("bootloader/hold-button"))
        } else {
            BLANK.to_vec()
        };
        let mut memory = vec![0; 1160];
        for (i, pixel) in screen.iter().enumerate() {
            memory[65 + i / 128 / 8 * 128 + i % 128] |= pixel << (i / 128 % 8);
        }
        Ok(memory)
    }

    fn usb_ports(&mut self) -> Result<Vec<UsbPort>, String> {
        let another_device = UsbPort {
            id: (0x2E8A, 0x000C),
            product: Some("Debug Probe (CMSIS-DAP)".into()),
            name: "/dev/ttyACM9".into(),
            ..Default::default()
        };
        let mut ports = vec![another_device];
        let is_new =
            self.is_in_update_mode() && self.time >= self.does.hold + self.does.port_appears;
        let is_old = self.time < self.does.port_stays && !self.was_pressed;
        if is_new || is_old {
            ports.push(self.does.port.clone());
            ports.extend(self.does.other_port.clone());
        }
        Ok(ports)
    }

    fn open_usb_port(&mut self, name: &str) -> Result<(), String> {
        self.opened.push(name.into());
        if self.does.port_opens {
            Ok(())
        } else {
            Err("Permission denied".into())
        }
    }

    fn frame(&mut self) -> Result<Option<u32>, String> {
        unimplemented!()
    }

    fn log(&mut self) -> Vec<LogLine> {
        if std::mem::take(&mut self.restarted) {
            return vec![LogLine::fault("the coaster restarted")];
        }
        if self.time < self.does.panics_at {
            return Vec::new();
        }
        self.does.panics_at = Duration::MAX;
        vec![LogLine::error(
            "3.1 panicked at a.rs".into(),
            "panicked at a.rs",
        )]
    }

    fn has_logged(&self, image: Image) -> bool {
        match image {
            Image::Bootloader => self.does.bootloader_logs,
            Image::Application => self.application_runs(),
        }
    }

    fn release(&self) -> Option<&Release> {
        Some(&self.expected)
    }
}

fn run_on(name: &str, id: &str, does: Behaviour) -> (Outcome, Pretend) {
    let test = suite::TESTS.iter().find(|test| test.id == id).unwrap();
    let evidence = Evidence::create(&new_folder(&format!("{id}-{name}"))).unwrap();
    let mut coaster = Pretend::new(does);
    let mut outcomes = run(
        std::slice::from_ref(test),
        &mut coaster,
        &evidence,
        &mut |_| {},
    );
    (outcomes.remove(0), coaster)
}

fn problem(name: &str, id: &str, does: Behaviour) -> String {
    run_on(name, id, does).0.problems.join("; ")
}

#[test]
fn identity_passes_with_the_right_files_and_about_screen() {
    assert_eq!(problem("right", "RT-01", Behaviour::default()), "");
}

#[test]
fn identity_names_the_wrong_files() {
    let does = Behaviour {
        wrong_files: vec!["a.bin".into(), "a.elf".into()],
        ..Default::default()
    };
    assert_eq!(
        problem("files", "RT-01", does),
        "a.bin is not the file in SHA256SUMS; a.elf is not the file in SHA256SUMS"
    );
}

#[test]
fn identity_needs_every_version_and_the_commit() {
    let change = |change: fn(&mut Release)| {
        let mut about = release(COMMIT);
        change(&mut about);
        Behaviour {
            about,
            ..Default::default()
        }
    };
    for (name, does) in [
        (
            "package",
            change(|r| r.versions.package = "2020.1.0".into()),
        ),
        (
            "application",
            change(|r| r.versions.application = "9.9.9".into()),
        ),
        (
            "bootloader",
            change(|r| r.versions.bootloader = "9.9.9".into()),
        ),
        ("license", change(|r| r.versions.license = "MIT".into())),
        (
            "commit",
            change(|r| r.commit = COMMIT.replace("92e", "92f")),
        ),
    ] {
        let problem = problem(name, "RT-01", does);
        assert!(
            problem.starts_with("no about screen within 1 s."),
            "{name}: {problem}"
        );
    }
}

#[test]
fn use_takes_5_minutes_with_10_visits_to_the_menu() {
    let (outcome, coaster) = run_on("right", "RT-02", Behaviour::default());
    assert_eq!(outcome.problems, [""; 0]);
    assert!(
        outcome.time >= Duration::from_secs(300),
        "{:?}",
        outcome.time
    );
    assert_eq!(coaster.visits, 10);
    assert_eq!(coaster.turns, [30, 60], "up and down");
}

#[test]
fn use_notices_what_is_wrong_in_the_menu() {
    let late_start = Behaviour {
        start: millis(5100),
        ..Default::default()
    };
    let missing_item = Behaviour {
        missing_item: Some(1),
        ..Default::default()
    };
    let opens_wrong = Behaviour {
        opens_at: 1,
        ..Default::default()
    };
    let no_exit = Behaviour {
        exit_works: false,
        ..Default::default()
    };
    for (name, does, start) in [
        ("late-start", late_start, "no wait screen within 5 s."),
        (
            "missing-item",
            missing_item,
            "no device-and-system screen within 1 s.",
        ),
        (
            "opens-wrong",
            opens_wrong,
            "no drink-monitoring screen within 1 s.",
        ),
        ("no-exit", no_exit, "no wait screen within 1 s."),
    ] {
        let problem = problem(name, "RT-02", does);
        assert!(problem.starts_with(start), "{name}: {problem}");
    }
}

#[test]
fn use_notices_a_panic_near_the_end() {
    let does = Behaviour {
        panics_at: Duration::from_secs(299),
        ..Default::default()
    };
    assert_eq!(problem("panic", "RT-02", does), "3.1 panicked at a.rs");
}

#[test]
fn update_mode_passes_when_it_starts_2_s_after_the_press() {
    for (name, hold) in [("right", 2000), ("earliest", 1850), ("latest", 2150)] {
        let does = Behaviour {
            hold: millis(hold),
            ..Default::default()
        };
        let (outcome, coaster) = run_on(name, "RT-03", does);
        assert_eq!(outcome.problems, [""; 0], "{name}");
        // The second of the two starts was let go early
        assert_eq!(coaster.all_let_go.len(), 2, "{name}");
        assert_eq!(coaster.all_let_go[1], millis(1000), "{name}");
        assert_eq!(coaster.update_requests, 1, "{name}: from the menu");
        assert!(coaster.application_runs(), "{name}: after the last reset");
        assert_eq!(coaster.restarts, 1, "{name}: that keeps what is stored");
    }
}

/// Issue #128
#[test]
fn update_mode_notices_input_that_is_lost_just_after_the_start() {
    let does = Behaviour {
        loses_input: millis(3500),
        ..Default::default()
    };
    let problem = problem("loses-input", "RT-03", does);
    assert!(
        problem.starts_with("no drink-monitoring screen within 1 s."),
        "{problem}"
    );
}

#[test]
fn update_mode_notices_a_wrong_hold_time_or_screen() {
    let hold = |hold| Behaviour {
        hold: millis(hold),
        ..Default::default()
    };
    let no_message = Behaviour {
        shows_hold_message: false,
        ..Default::default()
    };
    let ends = Behaviour {
        update_mode_ends: millis(3000),
        ..Default::default()
    };
    let hangs = Behaviour {
        hangs_after_letting_go: true,
        ..Default::default()
    };
    for (name, does, start) in [
        ("early", hold(1700), "no hold-button screen at 1.8 s"),
        (
            "late",
            hold(2300),
            "no waiting-for-firmware screen within 2.2 s.",
        ),
        (
            "no-message",
            no_message,
            "no hold-button screen within 1 s.",
        ),
        ("ends", ends, "no waiting-for-firmware screen at 4.0 s"),
        ("hangs", hangs, "no wait screen within 5 s."),
    ] {
        let problem = problem(name, "RT-03", does);
        assert!(problem.starts_with(start), "{name}: {problem}");
    }
}

#[test]
fn update_mode_notices_what_is_wrong_in_the_menu() {
    let change = |change: fn(&mut Behaviour)| {
        let mut does = Behaviour::default();
        change(&mut does);
        does
    };
    for (name, does, start) in [
        (
            "no-item",
            change(|does| does.menu_has_update_mode = false),
            "no update-mode-item screen within 1 s.",
        ),
        (
            "yes-first",
            change(|does| does.yes_is_first = true),
            "no update-mode-no screen within 1 s.",
        ),
        (
            "no-start",
            change(|does| does.menu_starts_update_mode = false),
            "no waiting-for-firmware screen within 5 s.",
        ),
        (
            "stays",
            change(|does| does.request_stays = true),
            "no wait screen within 5 s.",
        ),
    ] {
        let problem = problem(name, "RT-03", does);
        assert!(problem.starts_with(start), "{name}: {problem}");
    }
}

#[test]
fn the_bootloader_must_log_something_in_update_mode() {
    let silent = || Behaviour {
        bootloader_logs: false,
        ..Default::default()
    };
    for id in ["RT-03", "RT-09"] {
        assert_eq!(
            problem("silent", id, silent()),
            "the bootloader logged nothing, so its errors cannot be seen"
        );
    }
    // Only the application runs
    assert_eq!(problem("silent", "RT-01", silent()), "");
}

#[test]
fn usb_identity_passes_with_the_right_names() {
    let (outcome, coaster) = run_on("right", "RT-09", Behaviour::default());
    assert_eq!(outcome.problems, [""; 0]);
    assert_eq!(coaster.opened, ["/dev/ttyACM0"]);

    // The port of an earlier run goes away when the application starts
    let does = Behaviour {
        port_stays: millis(3000),
        ..Default::default()
    };
    assert_eq!(problem("goes-away", "RT-09", does), "");
}

#[test]
fn usb_identity_notices_wrong_names_and_ports() {
    let port = |change: fn(&mut UsbPort)| {
        let mut does = Behaviour::default();
        change(&mut does.port);
        does
    };
    let late = Behaviour {
        port_appears: millis(8000),
        ..Default::default()
    };
    let old = Behaviour {
        port_stays: Duration::MAX,
        ..Default::default()
    };
    let closed = Behaviour {
        port_opens: false,
        ..Default::default()
    };
    let two = Behaviour {
        other_port: Some(Behaviour::default().port),
        ..Default::default()
    };
    for (name, does, problem) in [
        (
            "product",
            port(|port| port.product = Some("SmartCoaster Test".into())),
            r#"the USB product is "SmartCoaster Test", not "SmartCoaster Bootloader""#,
        ),
        (
            "manufacturer",
            port(|port| port.manufacturer = None),
            r#"the USB manufacturer is "", not "SmartCoaster""#,
        ),
        (
            "id",
            port(|port| port.id = (0x1209, 0x4005)),
            "no serial port with USB IDs 1209:4004 within 5 s",
        ),
        (
            "late",
            late,
            "no serial port with USB IDs 1209:4004 within 5 s",
        ),
        (
            "old",
            old,
            "there is a serial port with USB IDs 1209:4004 while the application runs",
        ),
        (
            "closed",
            closed,
            "/dev/ttyACM0 did not open within 5 s: Permission denied",
        ),
        (
            "two",
            two,
            "there are 2 serial ports with USB IDs 1209:4004",
        ),
    ] {
        assert_eq!(self::problem(name, "RT-09", does), problem, "{name}");
    }
}
