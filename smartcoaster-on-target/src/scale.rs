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

//! The raw readings of the real scale, and what they must be like.

/// The scale of the test coaster changes by 0.61 g for 128 counts (DR-0038). Another load cell can differ.
pub const GRAMS_PER_COUNT: f64 = 0.61 / 128.0;

/// The coaster takes a reading this often.
const PERIOD_MS: u32 = 250;
/// The scale's chip measures this often, so a reading can be this late.
const LATE_MS: u32 = 100;
/// The drink monitor takes a weight as stable when readings are within 5 g of each other.
const NOISE_GRAMS: f64 = 2.5;
/// The drink monitor acts on a change of more than this.
const FALSE_GRAMS: f64 = 10.0;
/// Until https://github.com/paulhampson/smart-coaster-fw/issues/126 is fixed. Then there must be none.
const FALSE_PERCENT: usize = 1;
/// The chip resets when its clock line is high for longer.
const HIGH_US: u32 = 60;

/// A line of the reply to `weight readings`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub number: u32,
    pub ms: u32,
    /// `None` if the driver gave an error
    pub counts: Option<i32>,
    /// The longest time that the clock line was high
    pub high_us: u32,
}

impl Reading {
    pub fn parse(line: &str) -> Result<Self, String> {
        let damaged = || format!("not a reading of the scale: {line:?}");
        let value = |name: &str| {
            let mut pairs = line.split(' ').filter_map(|pair| pair.split_once('='));
            let pair = pairs.find(|(found, _)| *found == name);
            pair.map(|(_, value)| value).ok_or_else(damaged)
        };
        let number = |name: &str| value(name)?.parse().map_err(|_| damaged());
        Ok(Self {
            number: number("number")?,
            ms: number("ms")?,
            counts: match value("counts")? {
                "error" => None,
                counts => Some(counts.parse().map_err(|_| damaged())?),
            },
            high_us: number("high-us")?,
        })
    }
}

/// The middle one of the readings that did not fail.
pub fn middle(readings: &[Reading]) -> Option<i32> {
    let mut counts: Vec<i32> = readings.iter().filter_map(|r| r.counts).collect();
    counts.sort_unstable();
    counts.get(counts.len() / 2).copied()
}

/// Gives what is wrong with readings that were taken one after the other, and a line that describes them.
pub fn check(name: &str, readings: &[Reading]) -> (Vec<String>, String) {
    let [first, .., last] = readings else {
        let problem = format!("{name}: no readings");
        return (vec![problem.clone()], problem);
    };
    let mut problems = Vec::new();
    for pair in readings.windows(2) {
        let (before, after) = (pair[0].number, pair[1].number);
        if after != before + 1 {
            problems.push(format!("no reading between {before} and {after}"));
        }
    }
    let periods = readings.len() as u32 - 1;
    let time_ms = last.ms - first.ms;
    let seconds = f64::from(time_ms) / 1000.0;
    if time_ms > periods * PERIOD_MS + LATE_MS {
        problems.push(format!(
            "{periods} readings took {seconds:.3} s, which is fewer than 4 per second"
        ));
    }

    let middle = middle(readings).unwrap_or_default();
    let (mut furthest, mut false_readings) = (0.0_f64, 0);
    for reading in readings {
        let number = reading.number;
        if reading.high_us > HIGH_US {
            problems.push(format!(
                "the clock line was high for {} us in reading {number}, more than {HIGH_US} us",
                reading.high_us
            ));
        }
        let Some(counts) = reading.counts else {
            problems.push(format!("reading {number} failed"));
            continue;
        };
        let grams = f64::from(counts.abs_diff(middle)) * GRAMS_PER_COUNT;
        if grams > FALSE_GRAMS {
            false_readings += 1;
            continue;
        }
        furthest = furthest.max(grams);
        if grams > NOISE_GRAMS {
            problems.push(format!(
                "reading {number} is {grams:.1} g from the middle, more than {NOISE_GRAMS} g"
            ));
        }
    }
    let count = readings.len();
    if false_readings * 100 > count * FALSE_PERCENT {
        problems.push(format!(
            "{false_readings} of {count} readings are false, more than {FALSE_PERCENT}%"
        ));
    }

    let rate = f64::from(periods) / seconds;
    let high_us = readings.iter().map(|r| r.high_us).max().unwrap_or_default();
    let note = format!(
        "{name}: {rate:.2} readings per second, at most {furthest:.1} g from the middle, {false_readings} false of \
         {count}, clock line high for at most {high_us} us"
    );
    let problems = problems.iter().map(|problem| format!("{name}: {problem}"));
    (problems.collect(), note)
}
