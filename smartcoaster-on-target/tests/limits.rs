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

//! Each limit of the tests, just within it and just beyond it.

use smartcoaster_on_target::limits::{
    Frames, Memory, blank_problem, idle_times, input_times, is_near_midnight, led_rates, memory_use,
};
use std::time::Duration;

const LIMIT: Duration = Duration::from_millis(200);

fn micros(times: &[u64]) -> Vec<Duration> {
    times.iter().copied().map(Duration::from_micros).collect()
}

#[test]
fn an_input_may_take_as_long_as_the_limit_and_no_longer() {
    let (problem, note) = input_times("presses", &micros(&[200_000, 10_000, 30_000]), LIMIT);
    assert_eq!(problem, None);
    assert_eq!(
        note,
        "3 presses: on the screen within 200 ms, half of them within 30 ms"
    );
    let (problem, note) = input_times("presses", &micros(&[200_001, 10_000, 30_000]), LIMIT);
    assert_eq!(
        problem.unwrap(),
        "1 of 3 presses took longer than 200 ms to reach the screen"
    );
    // Rounded up, so that it does not look as if it was within the limit
    assert!(note.contains("within 201 ms"), "{note}");
    assert!(input_times("presses", &[], LIMIT).0.is_some());
}

fn frames(list: &[(u32, u32, u32)]) -> Vec<Frames> {
    let lines = list
        .iter()
        .map(|(number, ms, late)| format!("number={number} ms={ms} late={late}"));
    lines.map(|line| Frames::parse(&line).unwrap()).collect()
}

#[test]
fn the_leds_must_keep_their_rate_in_every_second() {
    let good = frames(&[(1000, 5000, 3), (1216, 6000, 3), (1480, 7000, 5)]);
    let (problem, note) = led_rates("monitoring", &good);
    assert_eq!(problem, None);
    assert_eq!(
        note,
        "monitoring: 216 to 264 updates per second, 2 of them late"
    );
    for (updates, rate) in [(215, 215), (265, 265), (0, 0)] {
        let bad = frames(&[(1000, 5000, 0), (1240, 6000, 0), (1240 + updates, 7000, 0)]);
        let (problem, note) = led_rates("monitoring", &bad);
        let expected = "monitoring: 1 of 2 seconds did not have 216 to 264 updates";
        assert_eq!(problem.as_deref(), Some(expected));
        assert!(note.contains(&rate.to_string()), "{note}");
    }
    // They have stopped, so the last update stays the same
    let stopped = frames(&[(1000, 5000, 0), (1000, 5000, 0)]);
    assert!(led_rates("monitoring", &stopped).0.is_some());
    assert!(led_rates("monitoring", &good[..1]).0.is_some());
    assert!(Frames::parse("number=1 ms=x late=0").is_err());
    assert!(Frames::parse("number=1 ms=2").is_err());
}

fn tasks(idle: u64) -> Vec<String> {
    let names = [
        "input",
        "led",
        "weighing",
        "clock",
        "storage",
        "display",
        "application",
        "drink-monitor",
    ];
    let mut lines: Vec<String> = names
        .iter()
        .map(|name| format!("task={name} idle-ms=3"))
        .collect();
    lines[1] = format!("task=led idle-ms={idle}");
    lines.push("channel=input waiting=0".into());
    lines
}

#[test]
fn every_task_must_have_run_lately() {
    let longest = Duration::from_millis(5000);
    assert_eq!(idle_times(&tasks(5000)), Ok(longest));
    let problem = idle_times(&tasks(5001)).unwrap_err();
    assert_eq!(problem, "the task led has not run for 5001 ms");
    let mut lines = tasks(3);
    lines.remove(4);
    let problem = idle_times(&lines).unwrap_err();
    assert_eq!(problem, "there is no task storage");
}

fn memory(heap: u32, stack: Option<u32>) -> Memory {
    let mut lines = vec![format!("heap-used={heap} heap-peak=9000 heap-size=16384")];
    lines.extend(stack.map(|peak| format!("stack-peak={peak} stack-size=1000")));
    Memory::parse(&lines).unwrap()
}

#[test]
fn the_heap_must_return_to_its_level_and_the_stack_have_room() {
    let before = [memory(2700, Some(10)), memory(2716, Some(10))];
    let check = |heap: [u32; 2], stack| {
        let after = heap.map(|heap| memory(heap, stack));
        memory_use(&before, &after, false)
    };
    let (problems, note) = check([3000, 2716], Some(750));
    assert_eq!(problems, [""; 0]);
    assert_eq!(
        note,
        "heap 2716 bytes before and 2716 after, stack peak 750 of 1000 bytes"
    );
    assert_eq!(
        check([2717, 2717], Some(750)).0,
        ["the heap in use rose from 2716 to 2717 bytes"]
    );
    assert_eq!(
        check([2716, 2716], Some(751)).0,
        ["the stack has used 751 of 1000 bytes, more than 75%"]
    );
    // Only the simulated coaster cannot measure its stack
    assert_eq!(
        check([2716, 2716], None).0,
        ["the coaster does not give the use of its stack"]
    );
    let after = [memory(2716, None)];
    let (problems, note) = memory_use(&before, &after, true);
    assert_eq!(problems, [""; 0]);
    assert_eq!(note, "heap 2716 bytes before and 2716 after");
}

#[test]
fn the_display_goes_off_after_5_minutes() {
    for (ms, is_right) in [
        (294_999, false),
        (295_000, true),
        (305_000, true),
        (305_001, false),
    ] {
        let problem = blank_problem(Duration::from_millis(ms));
        assert_eq!(problem.is_none(), is_right, "{ms}: {problem:?}");
    }
}

#[test]
fn midnight_is_near_for_two_minutes_on_each_side() {
    for (time, is_near) in [
        ("23:57:59", false),
        ("23:58:00", true),
        ("00:00:00", true),
        ("00:01:59", true),
        ("00:02:00", false),
        ("12:00:00", false),
    ] {
        let now = format!("2027-01-02T{time}").parse().unwrap();
        assert_eq!(is_near_midnight(now), is_near, "{time}");
    }
}
