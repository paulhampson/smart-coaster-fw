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

//! Reads text from a screen, for values that no reference image can have.

use crate::screen::Canvas;
use embedded_graphics::Drawable;
use embedded_graphics::geometry::Point;
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::mono_font::ascii::FONT_6X10;
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::text::{Baseline, Text};
use smartcoaster_core::hmi::display_recorder::WIDTH;
use std::sync::LazyLock;

/// The size of a character in the font of the menus and diagnostic screens.
const CELL: (usize, usize) = (6, 10);

/// 1 for each lit pixel, from left to right, then down.
type Cell = [u8; CELL.0 * CELL.1];

static FONT: LazyLock<Vec<(char, Cell)>> =
    LazyLock::new(|| (' '..='~').map(|c| (c, draw(c))).collect());

fn draw(c: char) -> Cell {
    let mut canvas = Canvas::new();
    let style = MonoTextStyle::new(&FONT_6X10, BinaryColor::On);
    let mut buffer = [0; 4];
    let text = Text::with_baseline(
        c.encode_utf8(&mut buffer),
        Point::zero(),
        style,
        Baseline::Top,
    );
    let Ok(_) = text.draw(&mut canvas);
    cell(&canvas.0, 0, 0)
}

/// The pixels where a character would be, if it had its top left corner here.
fn cell(pixels: &[u8], x: usize, y: usize) -> Cell {
    std::array::from_fn(|i| pixels[(y + i / CELL.0) * WIDTH + x + i % CELL.0])
}

/// Reads the row of text whose top is at `y`, from the left edge. Gives nothing if any of it is not plain text.
pub fn read_row(pixels: &[u8], y: usize, columns: usize) -> Option<String> {
    let mut row = String::new();
    for column in 0..columns {
        let cell = cell(pixels, column * CELL.0, y);
        let (c, _) = FONT.iter().find(|(_, drawn)| *drawn == cell)?;
        row.push(*c);
    }
    Some(row.trim_end().into())
}
