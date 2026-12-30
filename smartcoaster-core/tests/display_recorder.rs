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

//! The display recorder passes everything on, and keeps an exact copy of each complete frame. T6 in the verification
//! plan.

use embedded_graphics::Pixel;
use embedded_graphics::draw_target::DrawTarget;
use embedded_graphics::geometry::Point;
use embedded_graphics::pixelcolor::BinaryColor;
use sh1106::displayrotation::DisplayRotation;
use sh1106::displaysize::DisplaySize;
use sh1106::interface::DisplayInterface;
use sh1106::mode::GraphicsMode;
use sh1106::mode::displaymode::DisplayModeTrait;
use sh1106::properties::DisplayProperties;
use smartcoaster_core::hmi::display_recorder::{DisplayMirror, HEIGHT, Recorder, WIDTH};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const DISPLAY_OFF: u8 = 0xAE;
const PAGES: usize = 8;

#[derive(Clone, Debug, PartialEq)]
enum Sent {
    Command(Vec<u8>),
    Data(Vec<u8>),
}

#[derive(Debug, PartialEq)]
struct Broken;

/// Stands in for the I2C link to the display. A clone is another handle to the same link.
#[derive(Clone, Default)]
struct Link {
    sent: Rc<RefCell<Vec<Sent>>>,
    is_broken: Rc<Cell<bool>>,
    /// Data transfers that still work before the link breaks
    breaks_after: Rc<Cell<Option<usize>>>,
    /// Whether the mirror could be read before each data transfer
    mirror: Option<&'static DisplayMirror>,
    readable: Rc<RefCell<Vec<bool>>>,
}

impl DisplayInterface for Link {
    type Error = Broken;

    fn init(&mut self) -> Result<(), Broken> {
        Ok(())
    }

    fn send_commands(&mut self, command: &[u8]) -> Result<(), Broken> {
        if self.is_broken.get() {
            return Err(Broken);
        }
        self.sent.borrow_mut().push(Sent::Command(command.to_vec()));
        Ok(())
    }

    fn send_data(&mut self, data: &[u8]) -> Result<(), Broken> {
        if let Some(mirror) = self.mirror {
            self.readable.borrow_mut().push(mirror.read().is_some());
        }
        match self.breaks_after.get() {
            Some(0) => return Err(Broken),
            Some(count) => self.breaks_after.set(Some(count - 1)),
            None => {}
        }
        self.sent.borrow_mut().push(Sent::Data(data.to_vec()));
        Ok(())
    }
}

fn new_mirror() -> &'static DisplayMirror {
    Box::leak(Box::new(DisplayMirror::new()))
}

/// A pattern with no symmetry, so that moved or mirrored pixels are noticed. Each seed gives a different one.
fn is_lit(seed: usize, x: usize, y: usize) -> bool {
    let mixed = (x * 31 + y * 17 + seed).wrapping_mul(0x9E37_79B9) >> 7;
    mixed.count_ones() % 2 == 1
}

fn draw<DI: DisplayInterface>(display: &mut GraphicsMode<DI>, seed: usize) {
    let pixels = (0..WIDTH * HEIGHT).map(|i| {
        let (x, y) = (i % WIDTH, i / WIDTH);
        let colour = BinaryColor::from(is_lit(seed, x, y));
        Pixel(Point::new(x as i32, y as i32), colour)
    });
    display.draw_iter(pixels).unwrap();
}

fn assert_shows(mirror: &DisplayMirror, seed: usize) {
    let frame = mirror.read().expect("no complete frame");
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            assert_eq!(frame.is_lit(x, y), is_lit(seed, x, y), "pixel {x}, {y}");
        }
    }
}

#[test]
fn everything_is_passed_on_unchanged() {
    let direct = Link::default();
    let mut display = GraphicsMode::new(DisplayProperties::new(
        direct.clone(),
        DisplaySize::Display128x64,
        DisplayRotation::Rotate0,
    ));
    let recorded = Link::default();
    let mut recorded_display = Recorder::graphics_mode(recorded.clone(), new_mirror());

    display.init().unwrap();
    recorded_display.init().unwrap();
    draw(&mut display, 1);
    draw(&mut recorded_display, 1);
    display.flush().unwrap();
    recorded_display.flush().unwrap();
    display.set_contrast(77).unwrap();
    recorded_display.set_contrast(77).unwrap();

    assert_eq!(direct.sent, recorded.sent);
    let sent = recorded.sent.borrow();
    let data = sent.iter().filter(|sent| matches!(sent, Sent::Data(_)));
    assert_eq!(data.count(), PAGES);
}

#[test]
fn every_pixel_of_each_frame_is_copied() {
    let mirror = new_mirror();
    let mut display = Recorder::graphics_mode(Link::default(), mirror);
    for seed in [1, 2] {
        draw(&mut display, seed);
        display.flush().unwrap();
        assert_shows(mirror, seed);
    }
}

#[test]
fn a_frame_is_given_out_only_when_complete() {
    let mirror = new_mirror();
    let link = Link {
        mirror: Some(mirror),
        ..Link::default()
    };
    let mut display = Recorder::graphics_mode(link.clone(), mirror);
    display.flush().unwrap();
    assert_eq!(mirror.read().unwrap().number, 2);
    display.flush().unwrap();
    assert_eq!(mirror.read().unwrap().number, 4);

    // The first page already replaces part of the frame before
    assert_eq!(*link.readable.borrow(), [false; 2 * PAGES]);
}

#[test]
fn a_frame_cut_short_is_never_given_out() {
    // The display may have taken part of the page that fails, so this includes the first page
    for complete_pages in 0..PAGES {
        let mirror = new_mirror();
        let link = Link::default();
        let mut display = Recorder::graphics_mode(link.clone(), mirror);
        draw(&mut display, 1);
        display.flush().unwrap();

        link.breaks_after.set(Some(complete_pages));
        draw(&mut display, 2);
        assert_eq!(display.flush(), Err(Broken));
        assert!(mirror.read().is_none(), "after {complete_pages} pages");

        link.breaks_after.set(None);
        display.flush().unwrap();
        assert_shows(mirror, 2);
    }
}

#[test]
fn power_and_contrast_are_followed() {
    let mirror = new_mirror();
    assert!(!mirror.is_on());
    let link = Link::default();
    let mut display = Recorder::graphics_mode(link.clone(), mirror);
    display.init().unwrap();
    assert!(mirror.is_on());
    display.set_contrast(77).unwrap();
    assert_eq!(mirror.contrast(), 77);

    // The display did not get this one
    link.is_broken.set(true);
    assert_eq!(display.set_contrast(200), Err(Broken));
    assert_eq!(mirror.contrast(), 77);

    let mut recorder = Recorder::new(Link::default(), mirror);
    recorder.send_commands(&[DISPLAY_OFF]).unwrap();
    assert!(!mirror.is_on());
}

/// A debug probe reads the mirror from memory, so its layout must not change unnoticed.
#[test]
fn the_layout_in_memory_is_fixed() {
    let mirror = new_mirror();
    let mut display = Recorder::graphics_mode(Link::default(), mirror);
    display.init().unwrap();
    display.set_contrast(77).unwrap();
    draw(&mut display, 1);
    display.flush().unwrap();

    const SIZE: usize = size_of::<DisplayMirror>();
    assert_eq!(SIZE, 1032);
    // SAFETY: the type has no padding before the last two bytes, which are not read
    let bytes = unsafe { core::slice::from_raw_parts((&raw const *mirror).cast::<u8>(), 1030) };
    assert_eq!(bytes[..4], 2u32.to_ne_bytes());
    assert_eq!(bytes[4..6], [1, 77]);
    for (i, byte) in bytes[6..].iter().enumerate() {
        let (x, top) = (i % WIDTH, i / WIDTH * 8);
        for bit in 0..8 {
            assert_eq!(byte >> bit & 1 == 1, is_lit(1, x, top + bit));
        }
    }
}
