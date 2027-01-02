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

//! SIM-CLI: the test commands themselves, sent to a simulated coaster over a pseudo-terminal.

mod common;

use common::{EMPTY, LOADED, Menu, assert_near, calibrated_coaster, load, new_coaster, number};
use smartcoaster_core::storage::settings::SettingValue;
use smartcoaster_core::test_cli::{MAX_REQUEST, Reply, format_request, layout_number, parse_reply};
use smartcoaster_sim::{Coaster, Failure};
use smartcoaster_test_macros::req;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

#[track_caller]
fn refused(coaster: &mut Coaster, command: &str, reason: &str) {
    assert_eq!(
        coaster.try_send(command),
        Err(reason.into()),
        "for `{command}`"
    );
}

/// Opens test mode, in which `status` gives the weight.
fn open_test_mode(coaster: &mut Coaster) {
    Menu::new().open(coaster, "Device & System", "Test Mode");
    assert_eq!(coaster.state(), "TestScreen");
}

fn weight(coaster: &mut Coaster) -> f64 {
    coaster.advance(1.0);
    number(&coaster.value("status", "weight"))
}

/// Every line that arrives until the coaster has been quiet for a while.
fn all_lines(coaster: &mut Coaster) -> Vec<String> {
    let mut lines = Vec::new();
    let mut quiet_since = Instant::now();
    while quiet_since.elapsed() < Duration::from_millis(400) {
        if let Some(line) = coaster.commands.line().unwrap() {
            lines.push(line);
            quiet_since = Instant::now();
        }
    }
    lines
}

#[test]
fn requests_and_replies_are_text_lines() {
    assert_eq!(
        format_request(17, "weight set 412.5"),
        "17 weight set 412.5\n"
    );
    // The CRC-16/IBM-3740 of "17 ok" and the others, worked out separately
    assert_eq!(parse_reply("17 ok *8A68\n"), Some((17, Reply::Done)));
    assert_eq!(
        parse_reply("18 : a=1 b=2 *B1DC\n"),
        Some((18, Reply::Data("a=1 b=2")))
    );
    assert_eq!(
        parse_reply("19 err bad-argument *E7D5"),
        Some((19, Reply::Failed("bad-argument")))
    );
}

#[test]
fn damaged_replies_are_noticed() {
    for line in [
        "",
        "17 ok",
        "17 ok *",
        "18 ok *8A68",
        "17 ok *8A6G",
        "17  ok *8A68",
        "ok *8A68",
    ] {
        assert_eq!(parse_reply(line), None, "for {line:?}");
    }
}

#[test]
#[req("SYS-09", "SET-12")]
fn version_describes_the_coaster() {
    let mut coaster = new_coaster("version");
    assert_eq!(
        coaster.get("version"),
        "version=1.2.3 package=2026.2.0 bootloader=0.5.0 commit=abc1234 build=simulated pcb=none"
    );
}

#[test]
#[req("SYS-09")]
fn status_gives_the_state_of_monitoring() {
    let mut coaster = calibrated_coaster("status");
    coaster.send("setting set target-daily 2000");
    load(&mut coaster, 400.0);
    load(&mut coaster, 0.0);
    load(&mut coaster, 250.0);
    let status = coaster.values("status");
    let text = |name: &str| status[name].as_str();
    assert_eq!(text("state"), "Monitoring");
    assert_eq!(text("substate"), "VesselPlaced");
    assert_eq!(text("layout"), "1");
    assert_eq!(text("mode"), "daily");
    assert_eq!(text("target"), "2000.0");
    assert_near("total", number(text("total")), 150.0, 0.5);
    assert_near("last hour", number(text("last-hour")), 150.0, 0.5);
    // It is just after 08:00. No target time is set, so it is 21:00
    assert_near("day rate", number(text("day-rate")), 150.0 / 8.0, 0.1);
    assert_near(
        "target rate",
        number(text("target-rate")),
        1850.0 / 13.0,
        0.5,
    );
}

#[test]
#[req("SYS-09")]
fn button_commands_press_the_button() {
    let mut coaster = calibrated_coaster("button");
    coaster.send("btn press");
    coaster.advance(0.5);
    assert_eq!(coaster.state(), "Settings");
    coaster.send("btn release");
    coaster.advance(0.5);
    Menu::new().leave(&mut coaster);

    // Only a press of 2 s leaves test mode
    let mut coaster = calibrated_coaster("button-hold");
    open_test_mode(&mut coaster);
    coaster.send("btn click");
    coaster.send("btn hold 1900");
    coaster.advance(0.5);
    assert_eq!(coaster.state(), "TestScreen");
    coaster.send("btn hold 2100");
    coaster.advance(0.5);
    assert_eq!(coaster.state(), "Settings");
    for command in ["btn hold", "btn", "btn tap"] {
        refused(&mut coaster, command, "unknown-command");
    }
    refused(&mut coaster, "btn hold long", "bad-argument");
}

/// The seconds since midnight on the coaster's clock.
fn time_of_day(coaster: &mut Coaster) -> i64 {
    let now = coaster.get("rtc get");
    let (_, time) = now.split_once('T').unwrap();
    time.split(':')
        .fold(0, |total, part| total * 60 + number(part) as i64)
}

#[test]
#[req("SYS-09")]
fn enc_turns_the_encoder_both_ways() {
    let mut coaster = calibrated_coaster("encoder");
    // The monitoring screens appear once something is placed
    load(&mut coaster, 300.0);
    for (steps, layout) in [(1, "2"), (3, "5"), (-2, "3"), (0, "3"), (-1, "2")] {
        coaster.turn(steps);
        coaster.advance(1.0);
        assert_eq!(coaster.value("status", "layout"), layout, "after {steps}");
    }
    for (command, layout) in [("enc 4 50", "1"), ("enc -2 1", "4")] {
        coaster.send(command);
        coaster.advance(1.0);
        assert_eq!(coaster.value("status", "layout"), layout, "after {command}");
    }
    for (command, seconds) in [("enc 60", 6), ("enc 60 1", 60), ("enc 60 20", 3)] {
        let before = time_of_day(&mut coaster);
        coaster.send(command);
        let taken = time_of_day(&mut coaster) - before;
        assert!((taken - seconds).abs() <= 1, "{command} took {taken} s");
    }
    for command in ["enc x", "enc 1 x", "enc 1 0", "enc 1 51", "enc 1 -10"] {
        refused(&mut coaster, command, "bad-argument");
    }
}

#[test]
#[req("SYS-09")]
fn weight_commands_replace_the_readings() {
    let mut coaster = calibrated_coaster("weight");
    open_test_mode(&mut coaster);
    coaster.send("weight set 250.4");
    assert_near("weight set", weight(&mut coaster), 250.4, 0.5);
    coaster.send(&format!("weight raw {LOADED}"));
    assert_near("weight raw", weight(&mut coaster), 500.0, 0.5);
    coaster.send(&format!("weight raw {}", 2 * EMPTY - LOADED));
    assert_near("negative weight", weight(&mut coaster), -500.0, 0.5);
    // The simulated scale has nothing on it
    coaster.send("weight real");
    assert_near("weight real", weight(&mut coaster), 0.0, 0.5);

    coaster.send("weight set 100");
    let mut readings = |noise| {
        coaster.send(&format!("weight noise {noise}"));
        let readings = (0..10).map(|_| weight(&mut coaster));
        let readings: Vec<f64> = readings.collect();
        let (low, high) = readings
            .iter()
            .fold((f64::MAX, f64::MIN), |(l, h), r| (l.min(*r), h.max(*r)));
        assert!(low > 80.0 && high < 120.0, "readings are {readings:?}");
        high - low
    };
    assert_eq!(readings(0), 0.0);
    // 4,000 counts are 10 g
    assert!(readings(4000) > 5.0);

    refused(&mut coaster, "weight set heavy", "bad-argument");
    refused(&mut coaster, "weight set 1e9", "bad-argument");
    refused(&mut coaster, "weight raw 8388608", "bad-argument");
    refused(&mut coaster, "weight noise -1", "bad-argument");
}

#[test]
#[req("SYS-09")]
fn weight_readings_lists_what_the_driver_gave() {
    let mut coaster = new_coaster("weight-readings");
    coaster.advance(20.0);
    // A replaced weight does not change them
    coaster.send("weight raw 5");
    coaster.advance(2.0);
    let lines = coaster.send("weight readings 0");
    assert_eq!(lines.len(), 32);
    let value = |line: &str, name: &str| -> i64 {
        let values = line.split(' ').map(|pair| pair.split_once('=').unwrap());
        let mut values = values.filter(|(n, _)| *n == name);
        values.next().unwrap().1.parse().unwrap()
    };
    for pair in lines.windows(2) {
        let step = |name| value(&pair[1], name) - value(&pair[0], name);
        assert_eq!(step("number"), 1);
        assert_eq!(step("ms"), 250);
    }
    for line in &lines {
        assert_near(
            "a reading",
            value(line, "counts") as f64,
            EMPTY.into(),
            40.0,
        );
        assert_eq!(value(line, "high-us"), 0);
    }

    let last = value(&lines[31], "number");
    assert_eq!(coaster.send(&format!("weight readings {last}")), [""; 0]);
    let after = format!("weight readings {}", last - 2);
    assert_eq!(coaster.send(&after), lines[30..]);
    refused(&mut coaster, "weight readings all", "bad-argument");
    refused(&mut coaster, "weight readings -1", "bad-argument");
}

#[test]
fn weight_set_refuses_what_is_not_a_number() {
    let mut coaster = calibrated_coaster("weight-nan");
    open_test_mode(&mut coaster);
    load(&mut coaster, 250.0);
    for grams in ["nan", "NaN", "inf", "-inf", "1e39"] {
        refused(&mut coaster, &format!("weight set {grams}"), "bad-argument");
    }
    assert_near("the weight", weight(&mut coaster), 250.0, 0.5);
}

#[test]
fn weight_set_needs_a_calibration() {
    let mut coaster = new_coaster("weight-uncalibrated");
    refused(&mut coaster, "weight set 100", "not-calibrated");
}

#[test]
#[req("SYS-09")]
fn fault_commands_are_checked() {
    let mut coaster = new_coaster("fault");
    refused(&mut coaster, "fault display on", "bad-argument");
    refused(&mut coaster, "fault scale maybe", "unknown-command");
}

#[test]
fn rtc_commands_read_and_set_the_clock() {
    let mut coaster = new_coaster("rtc");
    coaster.send("rtc set 2028-02-28T23:59:50");
    coaster.advance(20.0);
    let time = coaster.get("rtc get");
    // Setting the clock takes up to two seconds
    assert!(
        ("2028-02-29T00:00:09".."2028-02-29T00:00:13").contains(&time.as_str()),
        "the time is {time}"
    );
    refused(&mut coaster, "rtc set 2028-02-30T00:00:00", "bad-argument");
}

#[test]
fn every_setting_can_be_read_and_written() {
    let mut coaster = new_coaster("setting");
    let settings = [
        ("led-brightness", "200"),
        ("display-brightness", "255"),
        ("display-timeout", "10"),
        ("layout", "3"),
        ("target-type", "1"),
        ("target-daily", "2500"),
        ("target-hourly", "150"),
        ("target-time", "21:30:00"),
        ("tare", "5250.5"),
        ("gradient", "0.04"),
        ("noise-bits", "4"),
    ];
    for (name, _) in settings {
        assert_eq!(coaster.get(&format!("setting get {name}")), "unset");
    }
    for (name, value) in settings {
        coaster.send(&format!("setting set {name} {value}"));
    }
    coaster.restart();
    for (name, value) in settings {
        assert_eq!(coaster.get(&format!("setting get {name}")), value, "{name}");
    }
    refused(&mut coaster, "setting get colour", "bad-argument");
    refused(&mut coaster, "setting set colour 1", "bad-argument");
    refused(&mut coaster, "setting set layout 256", "bad-argument");
    refused(&mut coaster, "setting set target-time noon", "bad-argument");
}

#[test]
fn settings_that_the_firmware_cannot_use_are_refused() {
    let mut coaster = calibrated_coaster("setting-refused");
    let cases = [
        ("tare", &["NaN", "inf", "-inf", "1e39"][..]),
        ("gradient", &["nan", "infinity"]),
        ("layout", &["5", "255"]),
        ("target-type", &["2", "255"]),
        ("noise-bits", &["25", "255"]),
    ];
    for (name, values) in cases {
        let before = coaster.get(&format!("setting get {name}"));
        for value in values {
            let command = format!("setting set {name} {value}");
            refused(&mut coaster, &command, "bad-argument");
        }
        coaster.restart();
        coaster.advance(1.0);
        assert_eq!(coaster.get(&format!("setting get {name}")), before);
    }
    // The largest that are allowed
    for (name, value) in [("layout", 4), ("target-type", 1), ("noise-bits", 24)] {
        coaster.send(&format!("setting set {name} {value}"));
    }
}

/// An older coaster could have such a value in its flash, although the commands refuse to put it there.
#[test]
fn a_stored_layout_that_does_not_exist_is_reported_as_it_is() {
    assert_eq!(layout_number(Some(SettingValue::SmallUInt(255))), 256);
    assert_eq!(layout_number(Some(SettingValue::SmallUInt(4))), 5);
    assert_eq!(layout_number(None), 1);
}

#[test]
fn log_commands_read_fill_and_clear_the_history() {
    let mut coaster = calibrated_coaster("log");
    load(&mut coaster, 400.0);
    load(&mut coaster, 0.0);
    load(&mut coaster, 250.0);
    // The record with the drink is the last one until the next minute
    let record = coaster.values("log dump 1");
    assert_near("drink", number(&record["drink"]), 150.0, 0.5);
    assert_near("total", number(&record["total"]), 150.0, 0.5);
    let now = coaster.get("rtc get");
    assert_eq!(record["time"][..16], now[..16], "the time of the record");

    coaster.send("log clear");
    assert_eq!(coaster.get("log count"), "0");
    coaster.send("log fill 100");
    assert_eq!(coaster.get("log count"), "100");
    let times = coaster.send("log dump 3");
    let minutes: Vec<_> = times.iter().map(|line| &line[5..21]).collect();
    assert_eq!(
        minutes,
        ["2026-03-14T07:58", "2026-03-14T07:59", "2026-03-14T08:00"]
    );
    // The last record can have another time
    coaster.send("log fill 3 2026-03-01T00:01:00");
    let times = coaster.send("log dump 3");
    let minutes: Vec<_> = times.iter().map(|line| &line[5..24]).collect();
    assert_eq!(
        minutes,
        [
            "2026-02-28T23:59:00",
            "2026-03-01T00:00:00",
            "2026-03-01T00:01:00"
        ]
    );
    for wrong in [
        "log fill x",
        "log fill 3 yesterday",
        "log fill x 2026-03-01T00:01:00",
    ] {
        refused(&mut coaster, wrong, "bad-argument");
    }
    // A full log drops the oldest records
    coaster.send("log fill 43600");
    let count = number(&coaster.get("log count"));
    assert!(
        (43_436.0..=43_520.0).contains(&count),
        "the log holds {count}"
    );
    // More than it can hold
    assert_eq!(coaster.send("log dump 100000").len() as f64, count);
    refused(&mut coaster, "log dump all", "bad-argument");
}

#[test]
#[req("SYS-10")]
fn display_commands_give_the_screen() {
    let mut coaster = calibrated_coaster("display");
    let before = coaster.values("display info");
    assert_eq!((&*before["on"], &*before["contrast"]), ("true", "128"));
    let first = coaster.screen();
    assert!(first.contains(&1), "the screen is empty");
    coaster.click();
    assert_ne!(coaster.screen(), first, "the menu looks the same");
    let after = coaster.values("display info");
    assert!(number(&after["frame"]) > number(&before["frame"]));
}

#[test]
fn led_get_gives_twelve_colours() {
    let mut coaster = calibrated_coaster("led");
    let mut seen = BTreeSet::new();
    for _ in 0..20 {
        coaster.advance(0.1);
        let colours = coaster.get("led get");
        let list: Vec<_> = colours.split(' ').collect();
        assert_eq!(list.len(), 12);
        let is_hex = |c: &&str| c.len() == 6 && u32::from_str_radix(c, 16).is_ok();
        assert!(list.iter().all(is_hex), "colours are {colours}");
        seen.insert(colours);
    }
    assert!(seen.len() > 5, "the pattern does not move");
}

#[test]
#[req("SYS-09", "LED-03")]
fn led_frames_counts_the_updates() {
    let mut coaster = calibrated_coaster("led-frames");
    let before = coaster.values("led frames");
    coaster.advance(10.0);
    let after = coaster.values("led frames");
    let passed = |name: &str| number(&after[name]) - number(&before[name]);
    assert_near("updates", passed("number"), 2400.0, 2.0);
    assert_near("time", passed("ms"), 10_000.0, 5.0);
    assert_eq!(passed("late"), 0.0);
    refused(&mut coaster, "led frames 1", "unknown-command");
}

#[test]
#[req("SYS-09")]
fn log_read_counts_the_records_as_log_count_does() {
    let mut coaster = calibrated_coaster("log-read");
    coaster.send("log clear");
    assert_eq!(coaster.get("log read"), "0");
    coaster.send("log fill 100");
    assert_eq!(coaster.get("log read"), "100");
    // It can be used again, also after the history has changed
    coaster.send("log fill 20");
    assert_eq!(coaster.get("log read"), "120");
    assert_eq!(coaster.get("log read"), coaster.get("log count"));
    refused(&mut coaster, "log read 1", "unknown-command");
}

#[test]
fn tasks_and_mem_describe_the_firmware() {
    let mut coaster = calibrated_coaster("tasks");
    let lines = coaster.send("tasks");
    let named = |kind: &str| -> Vec<_> {
        let names = lines.iter().filter_map(|line| line.strip_prefix(kind));
        names.map(|name| name.split(' ').next().unwrap()).collect()
    };
    assert_eq!(
        named("task="),
        [
            "input",
            "led",
            "weighing",
            "clock",
            "observer",
            "storage",
            "display",
            "application",
            "drink-monitor"
        ]
    );
    assert_eq!(
        named("channel="),
        [
            "application",
            "drink-monitor",
            "input",
            "ui-action",
            "weight",
            "weight-request",
            "settings"
        ]
    );
    let idle = lines.iter().find(|line| line.starts_with("task=input"));
    let idle = number(idle.unwrap().split_once("idle-ms=").unwrap().1);
    assert!(idle > 2500.0, "the input task ran {idle} ms ago");

    let memory = coaster.values("mem");
    let value = |name: &str| number(&memory[name]);
    assert_eq!(value("heap-size"), 16384.0);
    assert!(0.0 < value("heap-used") && value("heap-used") <= value("heap-peak"));
}

#[test]
fn reset_keeps_only_the_flash_and_the_clock() {
    let mut coaster = calibrated_coaster("reset");
    load(&mut coaster, 300.0);
    coaster.click();
    assert_eq!(coaster.state(), "Settings");
    let before = coaster.get("rtc get");
    let records = number(&coaster.get("log count"));
    coaster.restart();
    assert_ne!(coaster.state(), "Settings");
    coaster.advance(3.0);
    assert_eq!(coaster.get("rtc get")[..16], before[..16]);
    assert!(number(&coaster.get("log count")) >= records);
    assert_eq!(coaster.get("setting get tare"), "5250");
}

#[test]
fn time_passes_only_when_it_is_asked_to() {
    let mut coaster = new_coaster("time");
    coaster.advance(5.0);
    let start = coaster.get("rtc get");
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(coaster.get("rtc get"), start);
    coaster.advance(3600.0);
    assert_eq!(coaster.get("rtc get"), start.replace("T08", "T09"));
    refused(&mut coaster, "sim advance -1", "bad-argument");
    refused(&mut coaster, "sim advance", "unknown-command");
}

#[test]
fn a_repeated_request_is_carried_out_once() {
    let mut coaster = calibrated_coaster("repeat");
    load(&mut coaster, 300.0);
    let request = "900 enc 1\n";
    coaster.commands.write(&request.repeat(3)).unwrap();
    let lines = all_lines(&mut coaster);
    assert_eq!(lines.len(), 3);
    for line in &lines {
        assert_eq!(parse_reply(line), Some((900, Reply::Done)));
    }
    coaster.advance(1.0);
    assert_eq!(coaster.value("status", "layout"), "2");

    // The same command with a new number is a new request
    coaster.commands.write("901 enc 1\n").unwrap();
    all_lines(&mut coaster);
    coaster.advance(1.0);
    assert_eq!(coaster.value("status", "layout"), "3");

    // So is the same line from another host, which starts by asking for the version
    coaster.commands.write("1 version\n901 enc 1\n").unwrap();
    all_lines(&mut coaster);
    coaster.advance(1.0);
    assert_eq!(coaster.value("status", "layout"), "4");
}

#[test]
fn a_refused_request_is_refused_again() {
    let mut coaster = new_coaster("repeat-refused");
    coaster.commands.write("900 enc x\n900 enc x\n").unwrap();
    let lines = all_lines(&mut coaster);
    assert_eq!(lines.len(), 2);
    for line in &lines {
        let refusal = Reply::Failed("bad-argument");
        assert_eq!(parse_reply(line), Some((900, refusal)));
    }
}

#[test]
fn requests_that_make_no_sense_do_nothing() {
    let mut coaster = new_coaster("nonsense");
    for request in ["\n", "hello\n", "x version\n", "-1 version\n", "17\n"] {
        coaster.commands.write(request).unwrap();
    }
    assert_eq!(all_lines(&mut coaster), [""; 0]);

    for command in ["dance", "VERSION", "log", "status now", "a b c d e f"] {
        refused(&mut coaster, command, "unknown-command");
    }

    let long = format!("900 version{}\n", " ".repeat(MAX_REQUEST) + "x");
    coaster.commands.write(&long).unwrap();
    let lines = all_lines(&mut coaster);
    assert_eq!(lines.len(), 1);
    let refusal = Reply::Failed("too-long");
    assert_eq!(parse_reply(&lines[0]), Some((900, refusal)));
}

#[test]
#[req("SYS-09")]
fn panic_stops_the_coaster() {
    let mut coaster = new_coaster("panic");
    assert_eq!(coaster.commands.send("panic"), Err(Failure::Closed));
    assert!(coaster.log().contains("panicked at"), "{}", coaster.log());
}
