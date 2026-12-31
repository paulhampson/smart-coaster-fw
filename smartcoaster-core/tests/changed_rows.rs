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

//! CT-DSP: which rows of the screen are sent. DSP-18 and DSP-19.
//!
//! The simulated display has its own memory, so that the tests see what a person would see.

use embedded_graphics::Drawable;
use embedded_graphics::geometry::{Point, Size};
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::primitives::{Primitive, PrimitiveStyle, Rectangle};
use sh1106::interface::DisplayInterface;
use sh1106::mode::GraphicsMode;
use smartcoaster_core::hmi::changed_rows::ChangedRows;
use smartcoaster_core::hmi::display_recorder::{DisplayMirror, Recorder, WIDTH};
use smartcoaster_test_macros::req;
use std::cell::RefCell;
use std::rc::Rc;

const ROWS: usize = 8;
const COLUMNS: usize = 132;
const FIRST_COLUMN: usize = 2;

/// What the memory holds before anything is written to it.
const NOISE: u8 = 0xA5;

#[derive(Debug, PartialEq)]
struct Broken;

struct Memory {
    pixels: [[u8; COLUMNS]; ROWS],
    row: usize,
    column: usize,
    /// The rows written since the last look
    written: Vec<usize>,
    /// The write of this row fails, after the display has taken half of it
    breaks_at: Option<usize>,
}

/// A clone is another handle to the same display.
#[derive(Clone)]
struct Panel(Rc<RefCell<Memory>>);

impl Panel {
    fn new() -> Self {
        Self(Rc::new(RefCell::new(Memory {
            pixels: [[NOISE; COLUMNS]; ROWS],
            row: 0,
            column: 0,
            written: Vec::new(),
            breaks_at: None,
        })))
    }

    fn take_written(&self) -> Vec<usize> {
        std::mem::take(&mut self.0.borrow_mut().written)
    }

    fn disturb(&self, row: usize) {
        self.0.borrow_mut().pixels[row].fill(NOISE);
    }

    fn break_at(&self, row: Option<usize>) {
        self.0.borrow_mut().breaks_at = row;
    }

    fn shows(&self, picture: &Picture) -> bool {
        let memory = self.0.borrow();
        (0..ROWS).all(|row| {
            let visible = &memory.pixels[row][FIRST_COLUMN..][..WIDTH];
            (0..WIDTH).all(|x| visible[x] == picture.column(row, x))
        })
    }
}

impl DisplayInterface for Panel {
    type Error = Broken;

    fn init(&mut self) -> Result<(), Broken> {
        Ok(())
    }

    fn send_commands(&mut self, command: &[u8]) -> Result<(), Broken> {
        let mut memory = self.0.borrow_mut();
        match *command {
            [low @ 0x00..=0x0F] => memory.column = memory.column & 0xF0 | usize::from(low),
            [high @ 0x10..=0x1F] => {
                memory.column = memory.column & 0x0F | usize::from(high & 0x0F) << 4;
            }
            [row @ 0xB0..=0xB7] => memory.row = usize::from(row & 0x0F),
            _ => {}
        }
        Ok(())
    }

    fn send_data(&mut self, data: &[u8]) -> Result<(), Broken> {
        let mut memory = self.0.borrow_mut();
        let (row, column) = (memory.row, memory.column);
        memory.written.push(row);
        let is_broken = memory.breaks_at == Some(row);
        let taken = if is_broken {
            data.len() / 2
        } else {
            data.len()
        };
        memory.pixels[row][column..][..taken].copy_from_slice(&data[..taken]);
        memory.column += taken;
        if is_broken { Err(Broken) } else { Ok(()) }
    }
}

/// One bar in each row, whose length is the number for that row.
#[derive(Clone, Default)]
struct Picture([u32; ROWS]);

impl Picture {
    /// The 8 pixels of one column of a row, as the display holds them.
    fn column(&self, row: usize, x: usize) -> u8 {
        if x < self.0[row] as usize { 0xFF } else { 0 }
    }
}

type Display = GraphicsMode<Recorder<ChangedRows<Panel>>>;

/// The coaster's display, before the first redraw.
fn new_display() -> (Panel, Display) {
    let panel = Panel::new();
    let mirror: &'static DisplayMirror = Box::leak(Box::new(DisplayMirror::new()));
    let mut display = Recorder::graphics_mode(ChangedRows::new(panel.clone(), mirror), mirror);
    display.init().unwrap();
    (panel, display)
}

fn redraw(display: &mut Display, picture: &Picture) -> Result<(), Broken> {
    display.clear();
    for (row, length) in picture.0.iter().enumerate() {
        let corner = Point::new(0, row as i32 * 8);
        Rectangle::new(corner, Size::new(*length, 8))
            .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
            .draw(display)
            .unwrap();
    }
    display.flush()
}

#[test]
#[req("DSP-18")]
fn the_first_redraw_sends_every_row() {
    // An empty picture is also what the recorder's copy holds at first, but not what the display does
    for picture in [Picture::default(), Picture([9; ROWS])] {
        let (panel, mut display) = new_display();
        redraw(&mut display, &picture).unwrap();
        assert_eq!(panel.take_written(), [0, 1, 2, 3, 4, 5, 6, 7]);
        assert!(panel.shows(&picture));
    }
}

#[test]
#[req("DSP-18")]
fn a_redraw_without_changes_sends_one_row() {
    let (panel, mut display) = new_display();
    let picture = Picture([9; ROWS]);
    redraw(&mut display, &picture).unwrap();
    for _ in 0..20 {
        panel.take_written();
        redraw(&mut display, &picture).unwrap();
        assert_eq!(panel.take_written().len(), 1);
        assert!(panel.shows(&picture));
    }
}

#[test]
#[req("DSP-18")]
fn changed_rows_and_at_most_one_more_are_sent() {
    let (panel, mut display) = new_display();
    let mut picture = Picture::default();
    redraw(&mut display, &picture).unwrap();
    for changes in 0..1 << ROWS {
        let changed: Vec<_> = (0..ROWS).filter(|row| changes >> row & 1 == 1).collect();
        for row in &changed {
            // Different from the last one, and never longer than the screen is wide
            picture.0[*row] = (picture.0[*row] + 1) % 128;
        }
        panel.take_written();
        redraw(&mut display, &picture).unwrap();

        assert!(panel.shows(&picture), "after a change of {changed:?}");
        let mut others = panel.take_written();
        others.retain(|row| !changed.contains(row));
        assert!(others.len() <= 1, "{others:?} sent as well as {changed:?}");
    }
}

#[test]
#[req("DSP-19")]
fn a_disturbed_row_is_repaired_within_eight_redraws() {
    let picture = Picture([9; ROWS]);
    for redraws_before in 1..=ROWS {
        for disturbed in 0..ROWS {
            let (panel, mut display) = new_display();
            for _ in 0..redraws_before {
                redraw(&mut display, &picture).unwrap();
            }
            panel.disturb(disturbed);
            assert!(!panel.shows(&picture));
            for _ in 0..8 {
                redraw(&mut display, &picture).unwrap();
            }
            assert!(panel.shows(&picture), "row {disturbed} is still wrong");
        }
    }
}

#[test]
#[req("DSP-19")]
fn a_row_whose_write_failed_is_sent_again() {
    let (before, after) = (Picture([9; ROWS]), Picture([99; ROWS]));
    for broken in 0..ROWS {
        // Also if the picture goes back to the last one that the display accepted
        for next in [&before, &after] {
            let (panel, mut display) = new_display();
            redraw(&mut display, &before).unwrap();

            panel.break_at(Some(broken));
            assert_eq!(redraw(&mut display, &after), Err(Broken));
            assert!(!panel.shows(&before) && !panel.shows(&after));

            panel.break_at(None);
            redraw(&mut display, next).unwrap();
            assert!(panel.shows(next), "row {broken} is still wrong");
        }
    }
}
