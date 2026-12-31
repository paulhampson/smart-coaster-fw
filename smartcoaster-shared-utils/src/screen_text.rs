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

use embedded_graphics::{
    mono_font::{MonoTextStyle, MonoTextStyleBuilder, ascii::FONT_6X10},
    pixelcolor::BinaryColor,
    prelude::*,
    text::{Alignment, Baseline, Text, TextStyleBuilder, renderer::TextRenderer},
};
use heapless::{CapacityError, String};

pub const DEFAULT_FONT_WIDTH: usize = 6;
pub const DEFAULT_TEXT_STYLE: MonoTextStyle<BinaryColor> = MonoTextStyleBuilder::new()
    .font(&FONT_6X10)
    .text_color(BinaryColor::On)
    .build();

pub fn draw_message_screen<D: DrawTarget<Color = BinaryColor>>(
    display: &mut D,
    message: &str,
) -> Result<(), D::Error> {
    let max_line_length = display.bounding_box().size.width as usize / DEFAULT_FONT_WIDTH;
    let formatted_message = add_newlines_to_string::<100>(message, max_line_length);
    draw_message_screen_no_reformat(display, &formatted_message, Alignment::Center)
}

pub fn draw_message_screen_no_reformat<D: DrawTarget<Color = BinaryColor>>(
    display: &mut D,
    message: &str,
    alignment: Alignment,
) -> Result<(), D::Error> {
    let centred_text_style = TextStyleBuilder::new()
        .alignment(alignment)
        .baseline(Baseline::Middle)
        .build();

    let line_count = message.lines().count().max(1) as i32;
    let line_height = DEFAULT_TEXT_STYLE.line_height() as i32;

    // With Baseline::Middle, `y` is the *middle of the first line*.
    // To center a block of N lines, shift up by half of the distance
    // between the first and last line centers: (N - 1) * line_height / 2.
    let block_center_offset = ((line_count - 1) * line_height) / 2;

    let bb = display.bounding_box();
    let screen_center_x = bb.size.width as i32 / 2;
    let screen_center_y = bb.size.height as i32 / 2;

    let x_pos: i32;
    match alignment {
        Alignment::Center => x_pos = screen_center_x,
        Alignment::Left => x_pos = 0,
        Alignment::Right => x_pos = bb.size.width as i32,
    }

    let y_pos = screen_center_y - block_center_offset;

    Text::with_text_style(
        message,
        Point::new(x_pos, y_pos),
        DEFAULT_TEXT_STYLE,
        centred_text_style,
    )
    .draw(display)?;
    Ok(())
}

/// Wraps text between words, so that no line is longer than `max_line_length` characters. A longer word is split, with a
/// hyphen after each part but the last. Text that does not fit in the result is cut off.
pub fn add_newlines_to_string<const S: usize>(input: &str, max_line_length: usize) -> String<S> {
    let mut result = String::<S>::new();
    // An error only means that the result is full
    let _ = push_wrapped(&mut result, input, max_line_length.max(1));
    // A cut can leave a space at the end, which would move centred text
    result.truncate(result.trim_end().len());
    result
}

/// Stops with an error at the first character for which there is no room.
fn push_wrapped<const S: usize>(
    result: &mut String<S>,
    input: &str,
    max_line_length: usize,
) -> Result<(), CapacityError> {
    for line in input.lines() {
        let mut current_length = 0;
        for word in line.split_whitespace() {
            let mut remaining = word.chars().count();
            if current_length > 0 && current_length + 1 + remaining <= max_line_length {
                result.push(' ')?;
                current_length += 1;
            } else if !result.is_empty() {
                result.push('\n')?;
                current_length = 0;
            }

            let mut characters = word.chars();
            while remaining > max_line_length {
                // Leave room for the hyphen, unless a line has only one character
                let part_length = (max_line_length - 1).max(1);
                for character in characters.by_ref().take(part_length) {
                    result.push(character)?;
                }
                if max_line_length > 1 {
                    result.push('-')?;
                }
                result.push('\n')?;
                remaining -= part_length;
            }
            for character in characters {
                result.push(character)?;
            }
            current_length += remaining;
        }
    }
    Ok(())
}
