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

//! The errors that the user can look up later. Any task reports them to `ERROR_LOG`, which does not wait for anything.
//! `store` keeps them in flash.
//!
//! The same error again within an hour adds to its entry, so a loose wire cannot push out everything else.

use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use core::cell::RefCell;
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_time::{Duration, Instant};
use heapless::Vec;
use strum::{EnumCount, FromRepr};

pub mod store;

pub static ERROR_LOG: SharedErrorLog = SharedErrorLog::new();

/// How many errors the log keeps
pub const CAPACITY: usize = 100;

/// An error that comes back within this time belongs to the same entry
const SAME_ERROR: Duration = Duration::from_secs(60 * 60);
/// How long an entry that keeps changing waits before it is stored again. This limits the wear of the flash
const STORE_AGAIN: Duration = Duration::from_secs(10 * 60);
/// How long after the start of the processor the clock may take to answer
const CLOCK_LIMIT_SECONDS: u64 = 5;

/// The numbers are in the flash of coasters in use. Add new kinds at the end, and do not use a number again.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumCount, FromRepr)]
pub enum ErrorKind {
    ScaleNotAnswering = 0,
    CalibrationFailed = 1,
    ClockNotAnswering = 2,
    ClockNotSet = 3,
    DisplayNotAnswering = 4,
    SettingNotSaved = 5,
    DrinkLogNotWritten = 6,
    DrinkLogNotRead = 7,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ErrorEnd {
    /// It still lasts
    Now,
    At(NaiveDateTime),
    NotKnown,
}

/// An error in the log.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoggedError {
    /// A later error has a higher number
    pub number: u32,
    /// `None` if newer firmware logged it, and this one does not know it
    pub kind: Option<ErrorKind>,
    /// `None` if it is not known
    pub first: Option<NaiveDateTime>,
    pub end: ErrorEnd,
    /// How often it happened
    pub count: u16,
}

impl LoggedError {
    /// What the user sees. It fits in a row of the display.
    pub fn name(&self) -> &'static str {
        match self.kind {
            Some(ErrorKind::ScaleNotAnswering) => "Scale not answering",
            Some(ErrorKind::CalibrationFailed) => "Calibration failed",
            Some(ErrorKind::ClockNotAnswering) => "Clock not answering",
            Some(ErrorKind::ClockNotSet) => "Clock was not set",
            Some(ErrorKind::DisplayNotAnswering) => "Display not answering",
            Some(ErrorKind::SettingNotSaved) => "Setting not saved",
            Some(ErrorKind::DrinkLogNotWritten) => "Drink log not written",
            Some(ErrorKind::DrinkLogNotRead) => "Drink log not read",
            None => "Unknown error",
        }
    }
}

/// Seconds since the year 2000, which is the first year of the clock. 0xFFFF_FFFF if the time is not known.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Time(u32);

impl Time {
    const NOT_KNOWN: Self = Self(u32::MAX);
    const START: NaiveDateTime = match NaiveDate::from_ymd_opt(2000, 1, 1) {
        Some(date) => date.and_time(chrono::NaiveTime::MIN),
        None => panic!("not a date"),
    };

    fn new(time: NaiveDateTime) -> Self {
        let seconds = (time - Self::START).num_seconds();
        u32::try_from(seconds).map_or(Self::NOT_KNOWN, Self)
    }

    fn date_time(self) -> Option<NaiveDateTime> {
        (self != Self::NOT_KNOWN).then(|| Self::START + TimeDelta::seconds(self.0.into()))
    }
}

/// An entry of the log. A hundred of them are in RAM, so they are small.
#[derive(Clone, Copy, PartialEq)]
struct Entry {
    /// 0 if there is no error here
    number: u32,
    first: Time,
    last: Time,
    count: u16,
    kind: u8,
    flags: u8,
}

/// The last time is the end of the error. Otherwise, it still lasts, or the power was lost during it
const HAS_ENDED: u8 = 1;
// The other flags are not stored
/// The first time is in seconds since the start of the processor, until the clock has been read
const FIRST_IS_UPTIME: u8 = 1 << 1;
const LAST_IS_UPTIME: u8 = 1 << 2;
/// It is not in flash as it is here
const HAS_CHANGED: u8 = 1 << 3;
/// The change must not wait
const IS_URGENT: u8 = 1 << 4;

const ENTRY_BYTES: usize = 16;

impl Entry {
    const NONE: Self = Self {
        number: 0,
        first: Time(0),
        last: Time(0),
        count: 0,
        kind: 0,
        flags: 0,
    };

    fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }

    fn to_bytes(self) -> [u8; ENTRY_BYTES] {
        let mut bytes = [0; ENTRY_BYTES];
        bytes[0] = self.kind;
        bytes[1] = self.flags & HAS_ENDED;
        bytes[2..4].copy_from_slice(&self.count.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.number.to_le_bytes());
        bytes[8..12].copy_from_slice(&self.first.0.to_le_bytes());
        bytes[12..].copy_from_slice(&self.last.0.to_le_bytes());
        bytes
    }

    fn from_bytes(bytes: &[u8; ENTRY_BYTES]) -> Self {
        let number = |at| u32::from_le_bytes(core::array::from_fn(|i| bytes[at + i]));
        let has_ended = bytes[1] & HAS_ENDED != 0;
        Self {
            number: number(4),
            first: Time(number(8)),
            // The power was lost during the error, so nobody knows when it ended
            last: if has_ended {
                Time(number(12))
            } else {
                Time::NOT_KNOWN
            },
            count: u16::from_le_bytes([bytes[2], bytes[3]]),
            kind: bytes[0],
            flags: HAS_ENDED,
        }
    }

    fn logged(&self) -> LoggedError {
        let time = |time: Time, is_uptime| match self.has(is_uptime) {
            true => None,
            false => time.date_time(),
        };
        LoggedError {
            number: self.number,
            kind: ErrorKind::from_repr(self.kind),
            first: time(self.first, FIRST_IS_UPTIME),
            end: if self.has(HAS_ENDED) {
                time(self.last, LAST_IS_UPTIME).map_or(ErrorEnd::NotKnown, ErrorEnd::At)
            } else {
                ErrorEnd::Now
            },
            count: self.count,
        }
    }
}

/// The latest entry of one kind of error since the start. The same error can still add to it.
#[derive(Clone, Copy)]
struct Recent {
    number: u32,
    /// When the error last began or ended
    at: Instant,
    stored_at: Option<Instant>,
    /// The flash says that the error has ended
    is_end_stored: bool,
}

/// Something that is not in flash yet.
#[derive(Clone, Copy)]
pub enum Change {
    /// The errors up to this number have been cleared
    Cleared(u32),
    Entry(StoredEntry),
}

/// Only for `store`, which cannot look inside.
#[derive(Clone, Copy)]
pub struct StoredEntry(Entry);

pub struct ErrorLog {
    /// Each entry is at the place that its number gives, so a new one takes the place of the oldest
    entries: [Entry; CAPACITY],
    recent: [Option<Recent>; ErrorKind::COUNT],
    /// The highest number in use
    newest: u32,
    /// The errors up to this number have been cleared
    cleared: u32,
    is_clear_stored: bool,
    /// An entry may have a change that is not stored
    has_changes: bool,
    /// When to try again, after the flash has failed
    store_from: Instant,
    /// The last reading of the clock, and when that was
    clock: Option<(NaiveDateTime, Instant)>,
}

const fn place(number: u32) -> usize {
    number as usize % CAPACITY
}

impl ErrorLog {
    pub const fn new() -> Self {
        Self {
            entries: [Entry::NONE; CAPACITY],
            recent: [None; ErrorKind::COUNT],
            newest: 0,
            cleared: 0,
            is_clear_stored: true,
            has_changes: false,
            store_from: Instant::MIN,
            clock: None,
        }
    }

    /// Reports an error that lasts. Does nothing if it has been reported already, and has not ended since.
    pub fn start(&mut self, kind: ErrorKind, now: Instant) {
        let (time, uptime) = self.time(now);
        let recent = self.recent[kind as usize];
        let same = recent.filter(|recent| now.saturating_duration_since(recent.at) <= SAME_ERROR);
        // One that still lasts is the same error, however long ago it began
        let lasting = recent.filter(|recent| {
            self.entry(recent.number)
                .is_some_and(|entry| !entry.has(HAS_ENDED))
        });
        if lasting.is_some() {
            return;
        }
        if let Some(recent) = same
            && let Some(entry) = self.entry(recent.number)
        {
            entry.count = entry.count.saturating_add(1);
            entry.flags &= !(HAS_ENDED | LAST_IS_UPTIME);
            entry.flags |= HAS_CHANGED;
            self.recent[kind as usize] = Some(Recent { at: now, ..recent });
        } else {
            self.newest += 1;
            let number = self.newest;
            self.entries[place(number)] = Entry {
                number,
                first: time,
                last: Time::NOT_KNOWN,
                count: 1,
                kind: kind as u8,
                flags: HAS_CHANGED | IS_URGENT | if uptime { FIRST_IS_UPTIME } else { 0 },
            };
            self.recent[kind as usize] = Some(Recent {
                number,
                at: now,
                stored_at: None,
                is_end_stored: false,
            });
        }
        self.has_changes = true;
    }

    /// Reports that something works. Does nothing if there was no error.
    pub fn end(&mut self, kind: ErrorKind, now: Instant) {
        let Some(recent) = self.recent[kind as usize] else {
            return;
        };
        let (time, uptime) = self.time(now);
        let Some(entry) = self.entry(recent.number) else {
            return;
        };
        if entry.has(HAS_ENDED) {
            return;
        }
        entry.last = time;
        entry.flags |= HAS_ENDED | HAS_CHANGED;
        if uptime {
            entry.flags |= LAST_IS_UPTIME;
        }
        if entry.count == 1 {
            entry.flags |= IS_URGENT;
        }
        self.recent[kind as usize] = Some(Recent { at: now, ..recent });
        self.has_changes = true;
    }

    /// Reports an error that is over at once.
    pub fn happen(&mut self, kind: ErrorKind, now: Instant) {
        self.start(kind, now);
        self.end(kind, now);
    }

    /// Takes the time from the clock. If the clock fails later, the time is worked out from the last reading.
    pub fn read_clock(&mut self, time: NaiveDateTime, now: Instant) {
        let is_first = self.clock.replace((time, now)).is_none();
        if is_first && now.as_secs() >= CLOCK_LIMIT_SECONDS {
            self.set_uptimes(|_| Time::NOT_KNOWN);
        } else if is_first {
            self.set_uptimes(|uptime| {
                let ago = now.as_secs().saturating_sub(uptime.into());
                Time::new(time - TimeDelta::seconds(ago as i64))
            });
        }
    }

    pub fn clear(&mut self) {
        self.entries = [Entry::NONE; CAPACITY];
        self.recent = [None; ErrorKind::COUNT];
        self.cleared = self.newest;
        self.is_clear_stored = false;
        // The user asked for it, so it does not wait even if the flash has failed
        self.store_from = Instant::MIN;
        self.has_changes = true;
    }

    pub fn newest_first(&self) -> impl Iterator<Item = LoggedError> {
        self.entries_newest_first().map(|entry| entry.logged())
    }

    /// Quicker than `newest_first`, because it works out no dates.
    pub fn numbers_newest_first(&self) -> impl Iterator<Item = u32> {
        self.entries_newest_first().map(|entry| entry.number)
    }

    pub fn get(&self, number: u32) -> Option<LoggedError> {
        let mut entries = self.entries_newest_first();
        let entry = entries.find(|entry| entry.number == number)?;
        Some(entry.logged())
    }

    fn entries_newest_first(&self) -> impl Iterator<Item = &Entry> {
        let oldest = self.newest.saturating_sub(CAPACITY as u32) + 1;
        let numbers = (oldest..=self.newest).rev();
        numbers.filter_map(|number| {
            let entry = &self.entries[place(number)];
            (entry.number == number).then_some(entry)
        })
    }

    fn entry(&mut self, number: u32) -> Option<&mut Entry> {
        let entry = &mut self.entries[place(number)];
        (entry.number == number).then_some(entry)
    }

    /// The time now, and whether it is the time since the start of the processor.
    fn time(&self, now: Instant) -> (Time, bool) {
        if let Some((time, read_at)) = self.clock {
            let since = now.saturating_duration_since(read_at).as_secs();
            (Time::new(time + TimeDelta::seconds(since as i64)), false)
        } else if now.as_secs() < CLOCK_LIMIT_SECONDS {
            (Time(now.as_secs() as u32), true)
        } else {
            (Time::NOT_KNOWN, false)
        }
    }

    /// Replaces the times since the start of the processor.
    fn set_uptimes(&mut self, time_at: impl Fn(u32) -> Time) {
        for entry in &mut self.entries {
            if entry.has(FIRST_IS_UPTIME) {
                entry.first = time_at(entry.first.0);
            }
            if entry.has(LAST_IS_UPTIME) {
                entry.last = time_at(entry.last.0);
            }
            entry.flags &= !(FIRST_IS_UPTIME | LAST_IS_UPTIME);
        }
    }

    /// Makes room for what is in flash. The errors that have been reported since the start come after it.
    fn begin_after(&mut self, newest: u32, cleared: u32) {
        // There is at most one of each kind, because all of this is soon after the start
        let reported: Vec<Entry, { ErrorKind::COUNT }> = self
            .entries_newest_first()
            .take(ErrorKind::COUNT)
            .copied()
            .collect();
        self.entries = [Entry::NONE; CAPACITY];
        for mut entry in reported {
            entry.number += newest;
            self.entries[place(entry.number)] = entry;
        }
        for recent in self.recent.iter_mut().flatten() {
            recent.number += newest;
        }
        self.newest += newest;
        self.cleared = if self.is_clear_stored {
            cleared
        } else {
            self.cleared + newest
        };
    }

    /// Adds an entry from flash. Call it after `begin_after`, and with the latest value of an entry last.
    fn restore(&mut self, entry: Entry) {
        let here = &mut self.entries[place(entry.number)];
        if entry.number > self.cleared && entry.number >= here.number {
            *here = entry;
        }
    }

    /// The next change to store, if there is one that need not wait.
    pub fn next_to_store(&mut self, now: Instant) -> Option<Change> {
        if !self.has_changes || now < self.store_from {
            return None;
        }
        if !self.is_clear_stored {
            return Some(Change::Cleared(self.cleared));
        }
        if self.clock.is_none() && now.as_secs() >= CLOCK_LIMIT_SECONDS {
            self.set_uptimes(|_| Time::NOT_KNOWN);
        }
        let mut has_changes = false;
        for entry in &self.entries {
            if !entry.has(HAS_CHANGED) {
                continue;
            }
            has_changes = true;
            let mut recent = self.recent.iter().flatten();
            let recent = recent.find(|recent| recent.number == entry.number);
            let stored_at = recent.and_then(|recent| recent.stored_at);
            // If the power were lost now, an old end would be shown. Once it is stored that the error is back, more
            // repeats can wait, so an error that comes and goes quickly does not wear out the flash
            let has_come_back =
                !entry.has(HAS_ENDED) && recent.is_some_and(|recent| recent.is_end_stored);
            let may_change_soon =
                stored_at.is_some_and(|at| now.saturating_duration_since(at) < STORE_AGAIN);
            if entry.has(FIRST_IS_UPTIME | LAST_IS_UPTIME)
                || may_change_soon && !entry.has(IS_URGENT) && !has_come_back
            {
                continue;
            }
            return Some(Change::Entry(StoredEntry(*entry)));
        }
        self.has_changes = has_changes;
        None
    }

    /// Says that a change is in flash.
    fn set_stored(&mut self, change: Change, now: Instant) {
        match change {
            Change::Cleared(number) => self.is_clear_stored = self.cleared == number,
            Change::Entry(StoredEntry(stored)) => {
                let mut recent = self.recent.iter_mut().flatten();
                if let Some(recent) = recent.find(|recent| recent.number == stored.number) {
                    recent.stored_at = Some(now);
                    recent.is_end_stored = stored.has(HAS_ENDED);
                }
                // It can have changed while it was stored
                if let Some(entry) = self.entry(stored.number)
                    && *entry == stored
                {
                    entry.flags &= !(HAS_CHANGED | IS_URGENT);
                }
            }
        }
    }

    fn set_not_stored(&mut self, change: Change, now: Instant) {
        let is_latest_clear = matches!(change, Change::Cleared(number) if number == self.cleared);
        if !self.is_clear_stored && !is_latest_clear {
            // The user cleared the log meanwhile, and that has not been tried yet
            return;
        }
        self.store_from = now + STORE_AGAIN;
    }
}

/// An error log that all tasks can use.
pub struct SharedErrorLog(Mutex<CriticalSectionRawMutex, RefCell<ErrorLog>>);

impl SharedErrorLog {
    pub const fn new() -> Self {
        Self(Mutex::new(RefCell::new(ErrorLog::new())))
    }

    /// Interrupts are off meanwhile, so `action` must be short.
    pub fn with<R>(&self, action: impl FnOnce(&mut ErrorLog) -> R) -> R {
        self.0.lock(|log| action(&mut log.borrow_mut()))
    }

    /// Reports an error that lasts. It can be reported again and again, until it ends.
    pub fn start(&self, kind: ErrorKind) {
        self.with(|log| log.start(kind, Instant::now()));
    }

    /// Reports that something works. It need not have failed before.
    pub fn end(&self, kind: ErrorKind) {
        self.with(|log| log.end(kind, Instant::now()));
    }

    /// Reports the start of an error, or its end.
    pub fn report<T, E>(&self, kind: ErrorKind, result: &Result<T, E>) {
        match result {
            Ok(_) => self.end(kind),
            Err(_) => self.start(kind),
        }
    }

    /// Reports an error that is over at once.
    pub fn happen(&self, kind: ErrorKind) {
        self.with(|log| log.happen(kind, Instant::now()));
    }

    /// Takes the time from the clock.
    pub fn read_clock(&self, time: NaiveDateTime) {
        self.with(|log| log.read_clock(time, Instant::now()));
    }

    pub fn clear(&self) {
        self.with(ErrorLog::clear);
    }
}
