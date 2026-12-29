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
//! UT-UTIL: text on message screens.

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::text::Alignment;
use proptest::prelude::*;
use smartcoaster_shared_utils::screen_text::{
    add_newlines_to_string, draw_message_screen, draw_message_screen_no_reformat,
};
use std::convert::Infallible;
use std::ops::RangeInclusive;
use std::panic::catch_unwind;

/// The number of characters that fit across the coaster's display.
const SCREEN_CHARACTERS: usize = 21;

/// The size of the text area beside the icon, when the scale fails while monitoring.
const ERROR_AREA: Size = Size::new(81, 54);

/// The message shown in that area.
const SCALE_ERROR: &str = "Scale reading failed. Restart device";

/// Messages that the application and the bootloader show across the whole display.
const FULL_WIDTH_MESSAGES: [&str; 8] = [
    "Starting up...",
    "Waiting for activity",
    "Remove items from device and press button",
    "Put 500g on device, then press button.",
    "Calibration complete",
    "Continue to hold button to enter update mode.",
    "Waiting for new firmware transfer.\nFirmware loader can be started.",
    "Installing new firmware.\nPlease wait.",
];

/// Wraps the text. The result has room for 100 characters, as on message screens.
fn wrap(text: &str, max_line_length: usize) -> String {
    add_newlines_to_string::<100>(text, max_line_length)
        .as_str()
        .to_owned()
}

/// The lines as they are seen, without the space at the end of each (issue #32).
fn visible_lines(text: &str, max_line_length: usize) -> Vec<String> {
    let wrapped = wrap(text, max_line_length);
    wrapped
        .lines()
        .map(|line| line.trim_end().to_owned())
        .collect()
}

// Wrapping

#[test]
fn wraps_only_when_the_line_is_full() {
    assert_eq!(visible_lines("abc def", 8), ["abc def"]);
    assert_eq!(visible_lines("abc def", 7), ["abc def"]);
    assert_eq!(visible_lines("abc def", 6), ["abc", "def"]);
    assert_eq!(visible_lines("abc def", 3), ["abc", "def"]);
}

#[test]
fn keeps_existing_lines() {
    assert_eq!(visible_lines("abc\ndef ghi", 7), ["abc", "def ghi"]);
    assert_eq!(visible_lines("abc\ndef\n", 7), ["abc", "def"]);
}

#[test]
fn leaves_out_empty_lines_and_extra_spaces() {
    assert_eq!(visible_lines("  abc   def ", 7), ["abc def"]);
    assert_eq!(visible_lines("abc\n\ndef", 7), ["abc", "def"]);
    assert!(visible_lines("", 7).is_empty());
}

#[test]
fn splits_a_long_word_with_hyphens() {
    let lines = visible_lines("abcdefghijklm", 5);
    assert!(lines.len() > 1);

    let (last, others) = lines.split_last().unwrap();
    assert!(others.iter().all(|line| line.ends_with('-')), "{lines:?}");
    let joined: String = others
        .iter()
        .map(|line| line.trim_end_matches('-'))
        .collect();
    assert_eq!(joined + last, "abcdefghijklm");
}

#[test]
fn firmware_messages_wrap_to_the_screen() {
    for message in FULL_WIDTH_MESSAGES {
        for line in visible_lines(message, SCREEN_CHARACTERS) {
            assert!(line.len() <= SCREEN_CHARACTERS, "{line:?}");
        }
    }
    assert_eq!(
        visible_lines(
            "Continue to hold button to enter update mode.",
            SCREEN_CHARACTERS
        ),
        ["Continue to hold", "button to enter", "update mode."]
    );
}

#[test]
#[should_panic(expected = "issue #32:")]
fn a_split_word_leaves_room_for_the_hyphen() {
    let lines = visible_lines("abcdefghijklm", 5);
    assert!(
        lines.iter().all(|line| line.len() <= 5),
        "issue #32: {lines:?} are not all within 5 characters"
    );
}

#[test]
#[should_panic(expected = "issue #32:")]
fn a_space_follows_a_split_word() {
    // The end of the split word is short, so "kl" fits after it wherever the word is split
    let lines = visible_lines("abcdefgh kl", 6);
    let words = lines.join(" ");
    assert!(
        words.ends_with(" kl"),
        "issue #32: the last word is joined to the one before in {lines:?}"
    );
}

#[test]
#[should_panic(expected = "issue #32:")]
fn text_that_does_not_fit_the_result_does_not_panic() {
    let text = "word ".repeat(30);
    let result = catch_unwind(|| wrap(&text, SCREEN_CHARACTERS));
    assert!(result.is_ok(), "issue #32: 150 characters caused a panic");
}

#[test]
#[should_panic(expected = "issue #32:")]
fn a_long_word_with_accents_does_not_panic() {
    // Each letter takes 3 bytes, so neither 5 bytes nor 4 bytes and a hyphen end between letters
    let result = catch_unwind(|| wrap("ếếếếếế", 5));
    assert!(result.is_ok(), "issue #32: accented letters caused a panic");
}

proptest! {
    #[test]
    fn words_that_fit_are_kept_and_never_too_wide(
        words in prop::collection::vec("[!-~]{1,21}", 0..20),
    ) {
        let wrapped = add_newlines_to_string::<500>(&words.join(" "), SCREEN_CHARACTERS);
        for line in wrapped.lines() {
            prop_assert!(line.trim_end().len() <= SCREEN_CHARACTERS, "{:?}", line);
        }
        prop_assert_eq!(wrapped.split_whitespace().collect::<Vec<_>>(), words);
    }
}

// Drawing

/// Records where pixels are lit, inside the display or not.
struct TestDisplay {
    size: Size,
    lit: Vec<Point>,
}

impl TestDisplay {
    fn new(size: Size) -> Self {
        Self {
            size,
            lit: Vec::new(),
        }
    }

    fn columns(&self) -> RangeInclusive<i32> {
        let columns = || self.lit.iter().map(|point| point.x);
        columns().min().unwrap()..=columns().max().unwrap()
    }

    fn rows(&self) -> RangeInclusive<i32> {
        let rows = || self.lit.iter().map(|point| point.y);
        rows().min().unwrap()..=rows().max().unwrap()
    }

    fn outside(&self) -> usize {
        let display = self.bounding_box();
        let outside = self.lit.iter().filter(|point| !display.contains(**point));
        outside.count()
    }
}

impl OriginDimensions for TestDisplay {
    fn size(&self) -> Size {
        self.size
    }
}

impl DrawTarget for TestDisplay {
    type Color = BinaryColor;
    type Error = Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Infallible>
    where
        I: IntoIterator<Item = Pixel<BinaryColor>>,
    {
        let lit = pixels.into_iter().filter(|pixel| pixel.1.is_on());
        self.lit.extend(lit.map(|pixel| pixel.0));
        Ok(())
    }
}

const SCREEN: Size = Size::new(128, 64);

fn draw(text: &str, size: Size) -> TestDisplay {
    let mut display = TestDisplay::new(size);
    draw_message_screen(&mut display, text).unwrap();
    display
}

fn draw_aligned(text: &str, alignment: Alignment) -> TestDisplay {
    let mut display = TestDisplay::new(SCREEN);
    draw_message_screen_no_reformat(&mut display, text, alignment).unwrap();
    display
}

// "H" is 5 pixels wide and 7 high, followed by 1 empty column. Lines are 10 pixels apart.

#[test]
fn aligns_text_left_right_and_centre() {
    // "HHH" takes 18 columns, of which the last is empty
    assert_eq!(draw_aligned("HHH", Alignment::Left).columns(), 0..=16);
    assert_eq!(draw_aligned("HHH", Alignment::Right).columns(), 111..=127);

    let columns = draw_aligned("HHH", Alignment::Center).columns();
    let (left, right) = (*columns.start(), 127 - columns.end());
    assert!((left - right).abs() <= 1, "margins {left} and {right}");
}

#[test]
fn centres_any_number_of_lines_vertically() {
    for lines in 1..=5 {
        let rows = draw_aligned(&vec!["H"; lines].join("\n"), Alignment::Left).rows();
        assert_eq!(rows.end() - rows.start() + 1, 7 + 10 * (lines as i32 - 1));

        let (above, below) = (*rows.start(), 63 - rows.end());
        assert!(
            (above - below).abs() <= 2,
            "{lines} lines have margins {above} and {below}"
        );
    }
}

#[test]
fn draws_nothing_for_empty_text() {
    assert!(draw("", SCREEN).lit.is_empty());
}

#[test]
fn firmware_messages_are_drawn_inside_the_screen() {
    for message in FULL_WIDTH_MESSAGES {
        assert_eq!(draw(message, SCREEN).outside(), 0, "{message:?}");
    }
}

#[test]
fn passes_on_an_error_from_the_display() {
    #[derive(Debug, PartialEq)]
    struct Broken;
    impl OriginDimensions for Broken {
        fn size(&self) -> Size {
            SCREEN
        }
    }
    impl DrawTarget for Broken {
        type Color = BinaryColor;
        type Error = Broken;
        fn draw_iter<I: IntoIterator<Item = Pixel<BinaryColor>>>(
            &mut self,
            _: I,
        ) -> Result<(), Broken> {
            Err(Broken)
        }
    }
    assert_eq!(draw_message_screen(&mut Broken, "text"), Err(Broken));
}

#[test]
#[should_panic(expected = "issue #32:")]
fn a_wrapped_message_is_centred() {
    let columns = draw("HHH", SCREEN).columns();
    let (left, right) = (*columns.start(), 127 - columns.end());
    assert!(
        (left - right).abs() <= 1,
        "issue #32: the margins are {left} and {right}"
    );
}

#[test]
#[should_panic(expected = "issue #32:")]
fn a_full_line_is_drawn_inside_the_screen() {
    let outside = draw(&"H".repeat(SCREEN_CHARACTERS), SCREEN).outside();
    assert_eq!(outside, 0, "issue #32: pixels outside the screen");
}

#[test]
#[should_panic(expected = "issue #32:")]
fn the_scale_error_is_drawn_inside_its_area() {
    let outside = draw(SCALE_ERROR, ERROR_AREA).outside();
    assert_eq!(outside, 0, "issue #32: pixels outside the text area");
}
