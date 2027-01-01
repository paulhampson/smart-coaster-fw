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

use crate::application::application_state::ApplicationState;
use crate::hmi::messaging::{UiActionChannelPublisher, UiRequestMessage};
use crate::hmi::screens::{UiDrawer, UiInput, UiInputHandler};
use crate::storage::error_log::{ERROR_LOG, ErrorEnd, LoggedError};
use chrono::{NaiveDateTime, Timelike};
use core::fmt::{Display, Formatter, Write};
use embedded_graphics::Drawable;
use embedded_graphics::draw_target::DrawTarget;
use embedded_graphics::geometry::Point;
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::mono_font::ascii::FONT_6X10;
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::text::{Baseline, Text};
use heapless::String;

const ROW_HEIGHT: i32 = 10;
/// The characters that fit in a row
const ROW_LENGTH: usize = 21;

/// Shows one error at a time, the newest first.
pub struct ErrorLogScreen {
    /// The number of the error that is shown, or `None` for the newest. New errors do not change which one it is
    shown: Option<u32>,
}

/// An error, and where it is in the log.
struct Shown {
    error: LoggedError,
    /// From 1, which is the newest
    position: usize,
    count: usize,
}

impl ErrorLogScreen {
    pub fn new() -> Self {
        Self { shown: None }
    }

    /// The newest one, if the one that was shown has gone.
    fn find(&self) -> Option<Shown> {
        ERROR_LOG.with(|log| {
            let count = log.numbers_newest_first().count();
            let index = log
                .numbers_newest_first()
                .position(|number| Some(number) == self.shown)
                .unwrap_or(0);
            let error = log.get(log.numbers_newest_first().nth(index)?)?;
            Some(Shown {
                error,
                position: index + 1,
                count,
            })
        })
    }

    /// Goes to the error at another position. Stays at the last one at each end.
    fn go_to(&mut self, next: impl FnOnce(usize) -> usize) {
        self.shown = self.find().map(|shown| {
            let position = next(shown.position);
            let number = ERROR_LOG.with(|log| log.numbers_newest_first().nth(position - 1));
            number.unwrap_or(shown.error.number)
        });
    }
}

impl UiInputHandler for ErrorLogScreen {
    async fn ui_input_handler(
        &mut self,
        input: UiInput,
        ui_channel_publisher: &UiActionChannelPublisher<'_>,
    ) {
        match input {
            UiInput::EncoderClockwise => self.go_to(|position| position + 1),
            UiInput::EncoderCounterClockwise => self.go_to(|position| position.max(2) - 1),
            UiInput::ButtonPress => ui_channel_publisher
                .publish_immediate(UiRequestMessage::ChangeState(ApplicationState::Settings)),
            // Keeps to the error that is shown from now on
            UiInput::DateTimeUpdate(_) => self.go_to(|position| position),
            _ => {}
        }
    }
}

struct Minutes(Option<NaiveDateTime>);

impl Display for Minutes {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        match self.0 {
            Some(time) => {
                write!(f, "{} {:02}:{:02}", time.date(), time.hour(), time.minute())
            }
            None => f.write_str("not known"),
        }
    }
}

impl Shown {
    fn rows(&self) -> Result<[String<ROW_LENGTH>; 5], core::fmt::Error> {
        let mut rows = [const { String::new() }; 5];
        let [position, name, from, to, count] = &mut rows;
        let error = &self.error;
        write!(position, "Error {} of {}", self.position, self.count)?;
        write!(name, "{}", error.name())?;
        let first = Minutes(error.first);
        match error.end {
            ErrorEnd::At(end) if error.first == Some(end) && error.count == 1 => {
                write!(from, "At   {first}")?;
            }
            end => {
                write!(from, "From {first}")?;
                match end {
                    ErrorEnd::Now => write!(to, "To   now")?,
                    ErrorEnd::At(end) => write!(to, "To   {}", Minutes(Some(end)))?,
                    ErrorEnd::NotKnown => write!(to, "To   not known")?,
                }
            }
        }
        match error.count {
            1 => write!(count, "Happened once")?,
            times => write!(count, "Happened {times} times")?,
        }
        Ok(rows)
    }
}

impl UiDrawer for ErrorLogScreen {
    fn draw<D>(&self, display: &mut D) -> Result<(), D::Error>
    where
        D: DrawTarget<Color = BinaryColor>,
    {
        let mut draw_row = |row: usize, text: &str| {
            let style = MonoTextStyle::new(&FONT_6X10, BinaryColor::On);
            let position = Point::new(0, row as i32 * ROW_HEIGHT);
            Text::with_baseline(text, position, style, Baseline::Top)
                .draw(display)
                .map(|_| ())
        };
        match self.find() {
            Some(shown) => {
                let rows = shown.rows().expect("every row has room");
                for (row, text) in rows.iter().enumerate() {
                    draw_row(row, text)?;
                }
            }
            None => draw_row(0, "No errors logged")?,
        }
        draw_row(5, "Press to return")
    }
}
