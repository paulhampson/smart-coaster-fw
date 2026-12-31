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
use core::cmp::min;
use core::fmt::{Arguments, Write};
use embedded_graphics::draw_target::DrawTarget;
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::{DrawTargetExt, Drawable, Point, Primitive, Size, Transform};
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle, Triangle};
use embedded_graphics::text::Alignment;
use embedded_graphics::text::renderer::TextRenderer;
use heapless::String;
use smartcoaster_shared_utils::screen_text::{
    DEFAULT_FONT_WIDTH, DEFAULT_TEXT_STYLE, draw_message_screen_no_reformat,
};

const REPOSITORY_PREFIX: &str = "Repository: ";
const REPOSITORY_SUFFIX: &str = "   ";

#[derive(Debug)]
struct ScrollingString {
    pub scroll_pos: u32,
    pub string: String<80>,
}

impl ScrollingString {
    pub fn new(string: String<80>) -> Self {
        Self {
            scroll_pos: 0,
            string,
        }
    }

    pub fn increment_scroll_pos(&mut self, increment_by: u32) {
        self.scroll_pos += increment_by;
        if self.scroll_pos >= self.string.len() as u32 {
            self.scroll_pos = 0;
        }
    }

    /// Calculate the start and end indices of the substring to display based on the screen width, font width, scroll position and string length.
    /// Will not give a substring that is longer than the string length.
    /// If no scrolling is required, it will return the indices for the full string.
    fn get_scroll_text_substring(&self, screen_width: u32, font_width: u32) -> &str {
        let (start_pos, end_pos) = if (screen_width / font_width) < self.string.len() as u32 {
            (
                self.scroll_pos as usize,
                min(
                    (self.scroll_pos + (screen_width / font_width)) as usize,
                    self.string.len(),
                ),
            )
        } else {
            // small enough to fit on screen
            (0, self.string.len())
        };
        &self.string[start_pos..end_pos]
    }
}

/// Details of the firmware build, for the About screen. The application's build script records them.
#[derive(Debug, Clone, Copy)]
pub struct BuildInfo {
    pub package_version: &'static str,
    pub bootloader_version: Option<&'static str>,
    pub version: &'static str,
    pub repository: &'static str,
    pub license: &'static str,
    /// All the tags on the commit, with spaces between them. `None` if they are not known.
    pub git_tags: Option<&'static str>,
    pub git_commit_hash_short: Option<&'static str>,
    pub git_dirty: Option<bool>,
}

/// The rows of text that the screen has room for.
const ROWS: usize = 6;
/// The right edge of the text. The arrows are to the right of it.
const TEXT_WIDTH: u32 = 120;
/// The point of an arrow, across the screen, and how far its other corners are from it.
const ARROW_CENTRE: i32 = 124;
const ARROW_SIZE: i32 = 3;

pub struct AboutScreen {
    start_entry_index: usize,
    lines: [ScrollingString; 7],
}

impl AboutScreen {
    pub fn new(build_info: &'static BuildInfo) -> Self {
        let dirty_indicator = if build_info.git_dirty.unwrap_or(true) {
            "+"
        } else {
            ""
        };
        let commit = build_info.git_commit_hash_short;
        // The release tag is `v` and the package version. The commit can have others, such as one of the web page
        let is_release_tag = |tag: &&str| tag.strip_prefix('v') == Some(build_info.package_version);
        let tag = match build_info.git_tags {
            Some(tags) => match tags.split(' ').find(is_release_tag) {
                Some(tag) => line(format_args!("Tag: {tag}")),
                None => line(format_args!("No tag")),
            },
            None => line(format_args!("")),
        };

        Self {
            start_entry_index: 0,
            lines: [
                line(format_args!("Pkg: {}", build_info.package_version)),
                line(format_args!("App: {}", build_info.version)),
                line(format_args!(
                    "Boot: {}",
                    build_info.bootloader_version.unwrap_or("unknown")
                )),
                line(format_args!(
                    "Commit: {}{dirty_indicator}",
                    commit.unwrap_or("unknown")
                )),
                tag,
                line(format_args!("License: {}", build_info.license)),
                line(format_args!(
                    "{REPOSITORY_PREFIX}{}{REPOSITORY_SUFFIX}",
                    build_info.repository
                )),
            ],
        }
    }

    /// Moves the lines that are too long. This is separate from drawing, because the draw function is (rightly) not
    /// allowed to modify data.
    pub fn update_pre_draw_actions<D>(&mut self, _display: &D)
    where
        D: DrawTarget<Color = BinaryColor>,
    {
        for line in &mut self.lines {
            line.increment_scroll_pos(1);
        }
    }

    fn last_start_entry_index(&self) -> usize {
        self.lines.len() - ROWS
    }
}

fn line(text: Arguments) -> ScrollingString {
    let mut string = String::new();
    string.write_fmt(text).expect("String too long");
    ScrollingString::new(string)
}

/// Draws a filled arrow with its point at `y`. Its base is `direction` times its size below that.
fn draw_arrow<D>(display: &mut D, y: i32, direction: i32) -> Result<(), D::Error>
where
    D: DrawTarget<Color = BinaryColor>,
{
    let base = y + direction * ARROW_SIZE;
    Triangle::new(
        Point::new(ARROW_CENTRE, y),
        Point::new(ARROW_CENTRE - ARROW_SIZE, base),
        Point::new(ARROW_CENTRE + ARROW_SIZE, base),
    )
    .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
    .draw(display)
}

impl UiInputHandler for AboutScreen {
    async fn ui_input_handler(
        &mut self,
        input: UiInput,
        ui_action_publisher: &UiActionChannelPublisher<'_>,
    ) {
        match input {
            UiInput::EncoderClockwise => {
                self.start_entry_index =
                    min(self.start_entry_index + 1, self.last_start_entry_index());
            }
            UiInput::EncoderCounterClockwise => {
                self.start_entry_index = self.start_entry_index.saturating_sub(1);
            }
            UiInput::ButtonPress => ui_action_publisher
                .publish_immediate(UiRequestMessage::ChangeState(ApplicationState::Settings)),
            _ => {}
        }
    }
}

impl UiDrawer for AboutScreen {
    fn draw<D>(&self, display: &mut D) -> Result<(), D::Error>
    where
        D: DrawTarget<Color = BinaryColor>,
    {
        let line_height = DEFAULT_TEXT_STYLE.line_height();
        let mut area = Rectangle::new(Point::zero(), Size::new(TEXT_WIDTH, line_height));
        for line in self.lines.iter().skip(self.start_entry_index).take(ROWS) {
            let text = line.get_scroll_text_substring(TEXT_WIDTH, DEFAULT_FONT_WIDTH as u32);
            draw_message_screen_no_reformat(&mut display.cropped(&area), text, Alignment::Left)?;
            area = area.translate(Point::new(0, line_height as i32));
        }

        if self.start_entry_index > 0 {
            draw_arrow(display, 2, 1)?;
        }
        if self.start_entry_index < self.last_start_entry_index() {
            let last_row = (ROWS as u32 - 1) * line_height;
            draw_arrow(display, last_row as i32 + 7, -1)?;
        }
        Ok(())
    }
}
