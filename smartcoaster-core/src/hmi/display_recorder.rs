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

//! Keeps a copy of what was sent to the display, so that a test can see the screen without a camera.
//!
//! The recorder sits between the `sh1106` driver and the display's I2C interface.

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering, fence};
use sh1106::displayrotation::DisplayRotation;
use sh1106::displaysize::DisplaySize;
use sh1106::interface::DisplayInterface;
use sh1106::mode::GraphicsMode;
use sh1106::mode::displaymode::DisplayModeTrait;
use sh1106::properties::DisplayProperties;

pub const WIDTH: usize = 128;
pub const HEIGHT: usize = 64;
const PAGE_HEIGHT: usize = 8;
pub(crate) const PAGES: usize = HEIGHT / PAGE_HEIGHT;
const FRAME_BYTES: usize = WIDTH * PAGES;

/// The controller has 132 columns, and the panel shows 128 of them, starting at this one.
const FIRST_COLUMN: usize = 2;

const SET_CONTRAST: u8 = 0x81;
const DISPLAY_OFF: u8 = 0xAE;
const DISPLAY_ON: u8 = 0xAF;

/// The latest screen. Only a [`Recorder`] writes to it.
///
/// A debug probe also reads it from memory, so the layout is fixed: frame counter at offset 0, on or off at 4, contrast
/// at 5, and pixels from 6. The counter is odd while a frame is being written. Each pixel byte is 8 pixels of one
/// column, with the top one in the lowest bit, and the bytes go from left to right, then down.
#[repr(C)]
pub struct DisplayMirror {
    frame: AtomicU32,
    on: AtomicBool,
    contrast: AtomicU8,
    pixels: [AtomicU8; FRAME_BYTES],
}

impl DisplayMirror {
    pub const fn new() -> Self {
        Self {
            frame: AtomicU32::new(0),
            on: AtomicBool::new(false),
            contrast: AtomicU8::new(0),
            pixels: [const { AtomicU8::new(0) }; FRAME_BYTES],
        }
    }

    pub fn is_on(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    pub fn contrast(&self) -> u8 {
        self.contrast.load(Ordering::Relaxed)
    }

    /// Copies the latest frame. Gives nothing if a frame is only partly written, so that a mix of two is never seen.
    pub fn read(&self) -> Option<Frame> {
        let number = self.frame.load(Ordering::Acquire);
        let pixels = core::array::from_fn(|i| self.pixels[i].load(Ordering::Relaxed));
        fence(Ordering::Acquire);
        let unchanged = number == self.frame.load(Ordering::Relaxed);
        (unchanged && number.is_multiple_of(2)).then_some(Frame { number, pixels })
    }

    /// Whether the last accepted picture has exactly these pixels in one page.
    pub(crate) fn row_is(&self, page: usize, data: &[u8]) -> bool {
        let row = self.pixels[page * WIDTH..][..WIDTH].iter();
        row.map(|pixels| pixels.load(Ordering::Relaxed))
            .eq(data.iter().copied())
    }

    fn start_frame(&self) {
        // Already odd if the frame before was cut short
        let number = self.frame.load(Ordering::Relaxed) | 1;
        self.frame.store(number, Ordering::Relaxed);
        fence(Ordering::Release);
    }

    fn finish_frame(&self) {
        let number = self.frame.load(Ordering::Relaxed);
        if !number.is_multiple_of(2) {
            self.frame.store(number.wrapping_add(1), Ordering::Release);
        }
    }
}

impl Default for DisplayMirror {
    fn default() -> Self {
        Self::new()
    }
}

/// One complete screen.
#[derive(Clone, PartialEq, Eq)]
pub struct Frame {
    /// Goes up by 2 with each frame
    pub number: u32,
    pixels: [u8; FRAME_BYTES],
}

impl Frame {
    /// Whether a pixel is lit. `x` counts from the left and `y` from the top.
    pub fn is_lit(&self, x: usize, y: usize) -> bool {
        let byte = self.pixels[y / PAGE_HEIGHT * WIDTH + x];
        byte & (1 << (y % PAGE_HEIGHT)) != 0
    }

    /// The pixels, laid out as in [`DisplayMirror`].
    pub fn bytes(&self) -> &[u8; FRAME_BYTES] {
        &self.pixels
    }
}

/// Passes everything on to the display, and copies what it accepted to a [`DisplayMirror`].
pub struct Recorder<DI> {
    display: DI,
    mirror: &'static DisplayMirror,
    page: usize,
    column: usize,
}

impl<DI: DisplayInterface> Recorder<DI> {
    pub fn new(display: DI, mirror: &'static DisplayMirror) -> Self {
        Self {
            display,
            mirror,
            page: 0,
            column: 0,
        }
    }

    /// The coaster's display, with a recorder in front of it.
    pub fn graphics_mode(display: DI, mirror: &'static DisplayMirror) -> GraphicsMode<Self> {
        GraphicsMode::new(DisplayProperties::new(
            Self::new(display, mirror),
            DisplaySize::Display128x64,
            DisplayRotation::Rotate0,
        ))
    }
}

impl<DI: DisplayInterface> DisplayInterface for Recorder<DI> {
    type Error = DI::Error;

    fn init(&mut self) -> Result<(), Self::Error> {
        self.display.init()
    }

    fn send_commands(&mut self, command: &[u8]) -> Result<(), Self::Error> {
        self.display.send_commands(command)?;
        match *command {
            [SET_CONTRAST, contrast] => self.mirror.contrast.store(contrast, Ordering::Relaxed),
            [DISPLAY_OFF] => self.mirror.on.store(false, Ordering::Relaxed),
            [DISPLAY_ON] => self.mirror.on.store(true, Ordering::Relaxed),
            [low @ 0x00..=0x0F] => self.column = self.column & 0xF0 | low as usize,
            [high @ 0x10..=0x1F] => {
                self.column = self.column & 0x0F | (high as usize & 0x0F) << 4;
            }
            [page @ 0xB0..=0xB7] => self.page = page as usize & 0x0F,
            _ => {}
        }
        Ok(())
    }

    fn send_data(&mut self, data: &[u8]) -> Result<(), Self::Error> {
        // Before sending, because the display can take part of a page and then fail
        if self.page == 0 && self.column <= FIRST_COLUMN {
            self.mirror.start_frame();
        }
        self.display.send_data(data)?;
        let row = &self.mirror.pixels[self.page * WIDTH..][..WIDTH];
        for byte in data {
            // The columns to the left and right of the panel are not seen
            let pixels = self
                .column
                .checked_sub(FIRST_COLUMN)
                .and_then(|x| row.get(x));
            if let Some(pixels) = pixels {
                pixels.store(*byte, Ordering::Relaxed);
            }
            self.column += 1;
        }
        if self.page == PAGES - 1 && self.column >= FIRST_COLUMN + WIDTH {
            self.mirror.finish_frame();
        }
        Ok(())
    }
}
