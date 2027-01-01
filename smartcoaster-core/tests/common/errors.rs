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

//! What the tests of the reports to the error log share.

use chrono::{NaiveDate, NaiveDateTime};
use embassy_futures::select::{Either, select};
use smartcoaster_core::storage::error_log::{ERROR_LOG, ErrorEnd, ErrorKind};

pub fn noon() -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    date.and_hms_opt(12, 0, 0).unwrap()
}

pub fn clean_start() {
    ERROR_LOG.clear();
    ERROR_LOG.read_clock(noon());
}

/// Each error in the log, how often it happened, and for how long in seconds, unless it still lasts
pub fn logged() -> Vec<(ErrorKind, u16, Option<i64>)> {
    ERROR_LOG.with(|log| {
        let errors = log.newest_first().map(|error| {
            let length = match error.end {
                ErrorEnd::Now => None,
                ErrorEnd::At(end) => Some((end - error.first.unwrap()).num_seconds()),
                ErrorEnd::NotKnown => panic!("the end is not known"),
            };
            (error.kind.unwrap(), error.count, length)
        });
        errors.collect()
    })
}

pub async fn run_with(task: impl Future, script: impl Future) {
    if let Either::First(_) = select(task, script).await {
        panic!("the task stopped");
    }
}
