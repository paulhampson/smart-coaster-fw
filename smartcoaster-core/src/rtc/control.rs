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

use crate::logging::{Debug2Format, debug, error, trace};
use crate::rtc::signal::{RTC_SET_TIME, RTC_TIME_UPDATE};
use crate::storage::error_log::{ERROR_LOG, ErrorKind};
use core::fmt::Debug;
use ds323x::{DateTimeAccess, NaiveDateTime};
use embassy_time::{Duration, Ticker};

pub struct RtcControl<RTC> {
    rtc: RTC,
    latest_dt: NaiveDateTime,
}

impl<RTC> RtcControl<RTC>
where
    RTC: DateTimeAccess<Error: Debug>,
{
    pub fn new(rtc: RTC) -> Self {
        let mut control = Self {
            rtc,
            latest_dt: NaiveDateTime::default(),
        };
        control.read();
        control
    }

    /// Gives nothing if the clock does not answer.
    fn read(&mut self) -> Option<NaiveDateTime> {
        let result = self.rtc.datetime();
        if let Ok(dt) = result {
            self.latest_dt = dt;
            // Before the report, so that an error ends at the right time
            ERROR_LOG.read_clock(dt);
        }
        ERROR_LOG.report(ErrorKind::ClockNotAnswering, &result);
        result.ok()
    }

    pub async fn run(&mut self) {
        let sender = RTC_TIME_UPDATE.sender();
        let mut one_second_ticker = Ticker::every(Duration::from_secs(1));
        loop {
            one_second_ticker.next().await;
            if let Some(new_time) = RTC_SET_TIME.try_take() {
                self.rtc.set_datetime(&new_time).unwrap_or_else(|e| {
                    error!("unable to set RTC time: {}", Debug2Format(&e));
                    ERROR_LOG.happen(ErrorKind::ClockNotSet);
                });
                debug!("Time set to {}", Debug2Format(&new_time));
            }
            if let Some(dt) = self.read() {
                trace!("New RTC time: {:?}", Debug2Format(&dt));
                sender.send(dt);
            }
        }
    }
}
