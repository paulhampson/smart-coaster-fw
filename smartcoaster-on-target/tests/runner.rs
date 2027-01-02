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

//! The runner reports every kind of failure, and goes on with the next test.

mod common;

use common::{BLANK, Pretend, new_folder};
use smartcoaster_on_target::clock::{clock, with_own_clock};
use smartcoaster_on_target::coaster::Coaster;
use smartcoaster_on_target::device::{Kind, LogLine};
use smartcoaster_on_target::evidence::Evidence;
use smartcoaster_on_target::reference::Reference;
use smartcoaster_on_target::runner::{Outcome, Test, Tests, run};
use smartcoaster_on_target::suite;
use std::path::Path;
use std::time::Duration;

const PASSES: Test = Test {
    id: "T-01",
    name: "Passes",
    requirements: &["SYS-01"],
    needs: Tests::TestImage,
    limit: Duration::from_secs(5),
    expected_errors: &[],
    run: |coaster| coaster.pause(Duration::from_secs(1)),
};

fn run_one(folder: &str, test: Test, device: &mut Pretend) -> Outcome {
    let evidence = Evidence::create(&new_folder(folder)).unwrap();
    let mut outcomes = run(&[test], device, &evidence, &mut |_| {});
    assert_eq!(outcomes.len(), 1);
    outcomes.remove(0)
}

fn logs(kind: Kind, text: &str) -> Pretend {
    let line = LogLine {
        kind,
        text: text.into(),
    };
    Pretend {
        log: vec![(Duration::from_millis(500), line)],
        ..Default::default()
    }
}

#[test]
fn a_failure_a_panic_and_a_hang_are_reported_and_the_run_goes_on() {
    fn hang(coaster: &mut Coaster) -> Result<(), String> {
        loop {
            coaster.pause(Duration::from_millis(10))?;
        }
    }
    let tests = [
        Test {
            run: |_| Err("the wrong colour".into()),
            ..PASSES
        },
        Test {
            run: |_| panic!("not what was expected"),
            ..PASSES
        },
        Test {
            run: hang,
            ..PASSES
        },
        PASSES,
    ];
    let mut device = Pretend::default();
    let evidence = Evidence::create(&new_folder("goes-on")).unwrap();
    let outcomes = run(&tests, &mut device, &evidence, &mut |_| {});

    let problems: Vec<_> = outcomes.iter().map(|o| o.problems.join("; ")).collect();
    assert_eq!(
        problems,
        [
            "the wrong colour",
            "the test panicked: not what was expected",
            "the test took longer than 5 s",
            "",
        ]
    );
    assert_eq!(device.starts, 4, "each test starts with a restart");
}

#[test]
fn a_test_that_ignores_its_time_limit_fails() {
    let test = Test {
        run: |coaster| {
            while coaster.pause(Duration::from_secs(1)).is_ok() {}
            Ok(())
        },
        ..PASSES
    };
    let outcome = run_one("ignores-limit", test, &mut Pretend::default());
    assert_eq!(outcome.problems, ["the test took longer than 5 s"]);
}

#[test]
fn an_error_in_the_log_fails_a_test_that_is_otherwise_fine() {
    let mut device = logs(Kind::Error, "Display flush failed");
    let outcome = run_one("error", PASSES, &mut device);
    assert_eq!(outcome.problems, ["error in the log: Display flush failed"]);
}

#[test]
fn an_error_as_the_test_ends_is_not_missed() {
    let mut device = logs(Kind::Error, "Display flush failed");
    device.log[0].0 = Duration::from_millis(1050);
    let outcome = run_one("late-error", PASSES, &mut device);
    assert_eq!(outcome.problems.len(), 1);
}

#[test]
fn an_expected_error_and_other_messages_do_not_fail_a_test() {
    let test = Test {
        expected_errors: &["Scale reading failed"],
        ..PASSES
    };
    let mut device = logs(Kind::Error, "2.5 Scale reading failed. Restart device");
    let outcome = run_one("expected-error", test, &mut device);
    assert_eq!(outcome.problems, [""; 0]);

    let mut device = logs(Kind::Message, "WARN No saved monitoring mode found");
    let outcome = run_one("warning", PASSES, &mut device);
    assert_eq!(outcome.problems, [""; 0]);
}

#[test]
fn a_fault_fails_a_test_at_once_even_if_it_is_expected() {
    let test = Test {
        expected_errors: &["restarted"],
        run: |coaster| coaster.pause(Duration::from_secs(4)),
        ..PASSES
    };
    let mut device = logs(Kind::Fault, "the coaster restarted");
    let outcome = run_one("fault", test, &mut device);
    assert_eq!(outcome.problems, ["the coaster restarted"]);
    assert!(device.time < Duration::from_secs(1), "{:?}", device.time);
}

#[test]
fn a_test_without_a_message_of_the_application_fails() {
    let mut device = logs(Kind::Message, "INFO bootloader - Bootloader starting");
    device.is_silent = true;
    let outcome = run_one("silent", PASSES, &mut device);
    assert_eq!(
        outcome.problems,
        ["the application logged nothing, so its errors cannot be seen"]
    );
}

#[test]
fn a_panic_of_the_firmware_is_a_fault_and_not_an_error() {
    let line = LogLine::error("3.1 panicked at a.rs".into(), "panicked at a.rs");
    assert_eq!(line.kind, Kind::Fault);
    let line = LogLine::error("3.1 Failed to save".into(), "Failed to save");
    assert_eq!(line.kind, Kind::Error);
}

#[test]
fn a_coaster_that_does_not_start_fails_the_test() {
    let mut device = Pretend {
        cannot_start: true,
        ..Default::default()
    };
    let outcome = run_one("no-start", PASSES, &mut device);
    assert_eq!(
        outcome.problems,
        ["the coaster did not start: there is no probe"]
    );
}

fn start_up() -> Test {
    let test = suite::TESTS.iter().find(|test| test.id == "HT-01");
    test.unwrap().clone()
}

fn waiting() -> Vec<u8> {
    suite::WAITING.screen()
}

#[test]
fn start_up_passes_with_any_time_in_the_status_bar() {
    let mut screen = waiting();
    screen[..128 * 10].fill(1);
    let mut device = Pretend {
        screens: vec![
            (Duration::from_millis(100), BLANK.into()),
            (Duration::from_millis(900), screen),
        ],
        ..Default::default()
    };
    let outcome = run_one("start-up", start_up(), &mut device);
    assert_eq!(outcome.problems, [""; 0]);
    assert_eq!(device.sent, ["status"]);
    assert!(device.time >= Duration::from_secs(5), "{:?}", device.time);
}

#[test]
fn start_up_fails_with_a_wrong_pixel_a_late_screen_or_none() {
    let mut wrong = waiting();
    wrong[128 * 10] ^= 1;
    let mut device = Pretend {
        screens: vec![(Duration::ZERO, wrong)],
        ..Default::default()
    };
    let outcome = run_one("wrong-pixel", start_up(), &mut device);
    assert_eq!(
        outcome.problems,
        ["no wait screen within 5 s. The closest screen had 1 other pixels"]
    );
    let files = Path::new(env!("CARGO_TARGET_TMPDIR")).join("wrong-pixel/HT-01");
    assert!(files.join("wait-closest.png").exists());
    assert!(files.join("wait-difference.png").exists());

    let mut device = Pretend {
        screens: vec![(Duration::from_millis(5100), waiting())],
        ..Default::default()
    };
    let outcome = run_one("late-screen", start_up(), &mut device);
    assert_eq!(
        outcome.problems,
        ["no wait screen within 5 s. No whole screen was read"]
    );
}

#[test]
fn start_up_needs_the_display_to_be_on() {
    let mut device = Pretend {
        screens: vec![(Duration::ZERO, waiting())],
        display_is_off_until: Duration::MAX,
        ..Default::default()
    };
    let outcome = run_one("display-off", start_up(), &mut device);
    assert_eq!(
        outcome.problems,
        [
            "no wait screen within 5 s. The closest screen had 0 other pixels, but the display was off"
        ]
    );

    device.display_is_off_until = Duration::from_secs(1);
    let outcome = run_one("display-on-later", start_up(), &mut device);
    assert_eq!(outcome.problems, [""; 0]);
}

#[test]
fn what_a_test_measured_is_reported_after_its_problems() {
    let test = Test {
        run: |coaster| {
            coaster.note("4.00 readings per second".into());
            coaster.problem("too much noise".into());
            coaster.note("3.1 g".into());
            Err("no vessel".into())
        },
        ..PASSES
    };
    let evidence = Evidence::create(&new_folder("notes")).unwrap();
    let mut lines = Vec::new();
    let mut device = Pretend::default();
    let report = &mut |line: &str| lines.push(line.to_string());
    let outcomes = run(&[test], &mut device, &evidence, report);
    assert_eq!(outcomes[0].problems, ["no vessel", "too much noise"]);
    assert_eq!(
        lines[1..],
        [
            "  no vessel",
            "  too much noise",
            "  4.00 readings per second",
            "  3.1 g"
        ]
    );
}

#[test]
fn a_restart_during_a_test_does_not_extend_its_time_limit() {
    let test = Test {
        run: |coaster| {
            loop {
                coaster.restart()?;
                coaster.pause(Duration::from_secs(1))?;
            }
        },
        ..PASSES
    };
    let mut device = Pretend::default();
    let outcome = run_one("restarts", test, &mut device);
    assert_eq!(outcome.problems, ["the test took longer than 5 s"]);
    assert_eq!((device.starts, device.restarts), (1, 6));
}

#[test]
fn only_the_rows_of_a_reference_are_compared() {
    const TOP: usize = 10;
    const BOTTOM: usize = 40;
    let test = Test {
        run: |coaster| {
            let reference = Reference {
                rows: TOP..BOTTOM,
                ..suite::WAITING
            };
            coaster.wait_for_screen(&reference, Duration::from_secs(1))
        },
        ..PASSES
    };
    for (row, is_compared) in [
        (TOP - 1, false),
        (TOP, true),
        (BOTTOM - 1, true),
        (BOTTOM, false),
    ] {
        let mut screen = waiting();
        screen[128 * row] ^= 1;
        let mut device = Pretend {
            screens: vec![(Duration::ZERO, screen)],
            ..Default::default()
        };
        let outcome = run_one(&format!("row-{row}"), test.clone(), &mut device);
        assert_eq!(outcome.passed(), !is_compared, "row {row}");
    }
}

#[test]
fn the_clock_is_put_right_after_a_test_that_passes_fails_or_panics() {
    let passes: Test = Test {
        limit: Duration::from_secs(200),
        run: |coaster| {
            with_own_clock(coaster, |coaster| {
                coaster.send("rtc set 2026-03-14T14:25:05")?;
                coaster.pause(Duration::from_secs(90))
            })
        },
        ..PASSES
    };
    let fails = Test {
        run: |coaster| {
            with_own_clock(coaster, |coaster| {
                coaster.send("rtc set 2026-03-14T14:25:05")?;
                coaster.pause(Duration::from_secs(90))?;
                Err("the wrong colour".into())
            })
        },
        ..passes.clone()
    };
    let panics = Test {
        run: |coaster| {
            with_own_clock(coaster, |coaster| {
                coaster.send("rtc set 2026-03-14T14:25:05")?;
                coaster.pause(Duration::from_secs(90))?;
                panic!("not what was expected")
            })
        },
        ..passes.clone()
    };
    for (name, test, problems) in [
        ("clock-passes", passes, vec![]),
        ("clock-fails", fails, vec!["the wrong colour"]),
        (
            "clock-panics",
            panics,
            vec!["the test panicked: not what was expected"],
        ),
    ] {
        let mut device = Pretend::default();
        let outcome = run_one(name, test, &mut device);
        assert_eq!(outcome.problems, problems);
        // From 23:59:00, 90 s later and a little more for the time that the commands take
        let last = device.sent.last().unwrap();
        let expected = ["rtc set 2027-01-02T00:00:31", "rtc set 2027-01-02T00:00:32"];
        assert!(expected.contains(&last.as_str()), "{last}");
    }
}

#[test]
fn the_time_is_asked_for_again_until_the_coaster_knows_it() {
    let test = Test {
        run: |coaster| {
            let now = clock(coaster)?;
            coaster.note(now.to_string());
            Ok(())
        },
        ..PASSES
    };
    let unknown = (Duration::ZERO, "1970-01-01T00:00:00");
    let mut device = Pretend {
        clock: vec![unknown, (Duration::from_secs(1), "2027-01-02T03:04:05")],
        ..Default::default()
    };
    let outcome = run_one("clock", test.clone(), &mut device);
    assert_eq!(outcome.problems, [""; 0]);
    assert_eq!(outcome.notes, ["2027-01-02 03:04:05"]);

    // It may never know it
    let mut device = Pretend {
        clock: vec![unknown],
        ..Default::default()
    };
    let outcome = run_one("no-clock", test, &mut device);
    assert_eq!(outcome.problems, ["the coaster does not know the time"]);
}

#[test]
fn only_the_ends_of_a_long_reply_are_kept() {
    fn commands(folder: &str, records: usize) -> String {
        let test = Test {
            run: |coaster| {
                let lines = coaster.send("log dump")?.len();
                coaster.note(lines.to_string());
                Ok(())
            },
            ..PASSES
        };
        let mut device = Pretend {
            records,
            ..Default::default()
        };
        let outcome = run_one(folder, test, &mut device);
        assert_eq!(
            outcome.notes,
            [records.to_string()],
            "the test gets all of it"
        );
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(folder);
        std::fs::read_to_string(folder.join("T-01/commands.txt")).unwrap()
    }
    assert_eq!(commands("whole-reply", 200).lines().count(), 201);
    let long = commands("long-reply", 201);
    assert_eq!(long.lines().count(), 1 + 10 + 1 + 10);
    for kept in [
        "record 0\n",
        "record 9\n",
        "181 lines left out\n",
        "record 191\n",
        "record 200\n",
    ] {
        assert!(long.contains(kept), "{kept}");
    }
}

/// Ends in each way, and replaces the firmware.
fn updates() -> [Test; 3] {
    let test = Test {
        needs: Tests::Update(&[]),
        ..PASSES
    };
    let fails = Test {
        run: |_| Err("the wrong colour".into()),
        ..test
    };
    let panics = Test {
        run: |_| panic!("not what was expected"),
        ..test
    };
    [test, fails, panics]
}

fn run_updates(folder: &str, device: &mut Pretend) -> (Vec<Outcome>, Vec<String>) {
    let evidence = Evidence::create(&new_folder(folder)).unwrap();
    let mut lines = Vec::new();
    let mut report = |line: &str| lines.push(line.to_string());
    let outcomes = run(&updates(), device, &evidence, &mut report);
    (outcomes, lines)
}

#[test]
fn the_coaster_is_recovered_after_a_pass_a_failure_and_a_panic() {
    let mut device = Pretend {
        screens: vec![(Duration::ZERO, suite::WAITING.screen())],
        ..Default::default()
    };
    let (outcomes, _) = run_updates("recovers", &mut device);
    assert_eq!(device.recoveries, 3);
    let problems: Vec<_> = outcomes.iter().map(|o| o.problems.join("; ")).collect();
    let panic = "the test panicked: not what was expected";
    assert_eq!(problems, ["", "the wrong colour", panic]);
    for outcome in outcomes {
        assert_eq!(outcome.notes, ["the coaster was recovered in 0 s"]);
    }

    let mut device = Pretend::default();
    run_one("no-recovery", PASSES, &mut device);
    assert_eq!(
        device.recoveries, 0,
        "other tests do not replace the firmware"
    );
}

#[test]
fn a_test_that_cannot_start_recovers_the_coaster_too() {
    let mut device = Pretend {
        cannot_start: true,
        ..Default::default()
    };
    let (outcomes, _) = run_updates("update-no-start", &mut device);
    assert_eq!(device.recoveries, 1);
    assert_eq!(
        outcomes[0].problems,
        [
            "the coaster did not start: there is no probe",
            "the coaster was not recovered: the coaster did not start: there is no probe",
        ]
    );
}

#[test]
fn nothing_runs_after_a_coaster_that_was_not_recovered() {
    let shows_nothing = Pretend::default();
    let cannot_be_flashed = Pretend {
        cannot_recover: true,
        ..Default::default()
    };
    for (folder, mut device, reason) in [
        (
            "no-screen",
            shows_nothing,
            "no wait screen within 5 s. No whole screen was read",
        ),
        ("no-flash", cannot_be_flashed, "the flash is broken"),
    ] {
        let (outcomes, lines) = run_updates(folder, &mut device);
        assert_eq!(device.recoveries, 1);
        assert_eq!(outcomes.len(), 3);
        let problem = format!("the coaster was not recovered: {reason}");
        assert_eq!(outcomes[0].problems, [problem]);
        let not_run = "not run, because the coaster was not recovered";
        assert_eq!(outcomes[1].problems, [not_run]);
        assert_eq!(lines.last().unwrap(), &format!("T-01 Passes: {not_run}"));
        assert!(!outcomes[2].passed());
    }
}
