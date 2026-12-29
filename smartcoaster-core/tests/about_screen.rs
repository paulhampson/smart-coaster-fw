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

//! UI-SET, in part: the About screen shows the build details it is given. SET-12.

use core::convert::Infallible;
use embedded_graphics::Pixel;
use embedded_graphics::draw_target::{DrawTarget, DrawTargetExt};
use embedded_graphics::geometry::{OriginDimensions, Point, Size};
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::primitives::Rectangle;
use embedded_graphics::text::Alignment;
use smartcoaster_core::hmi::screens::UiDrawer;
use smartcoaster_core::hmi::screens::settings_screens::about::{AboutScreen, BuildInfo};
use smartcoaster_shared_utils::screen_text::draw_message_screen_no_reformat;
use smartcoaster_test_macros::req;

const LINE_HEIGHT: u32 = 10;

const BUILD_INFO: BuildInfo = BuildInfo {
    name: "coaster",
    version: "1.2.3",
    repository: "https://example.com/repository",
    license: "GPL-3.0",
    git_version: Some("v1.2.3"),
    git_commit_hash_short: Some("abc1234"),
    git_dirty: Some(false),
};

#[derive(PartialEq)]
struct Screen(Vec<bool>);

impl Screen {
    fn new() -> Self {
        Self(vec![false; 128 * 64])
    }

    /// The pixels as text, so that a failure can be read
    fn picture(&self) -> String {
        self.0
            .chunks(128)
            .map(|row| row.iter().map(|p| if *p { '#' } else { '.' }).collect())
            .collect::<Vec<String>>()
            .join("\n")
    }
}

impl OriginDimensions for Screen {
    fn size(&self) -> Size {
        Size::new(128, 64)
    }
}

impl DrawTarget for Screen {
    type Color = BinaryColor;
    type Error = Infallible;

    fn draw_iter<I: IntoIterator<Item = Pixel<BinaryColor>>>(
        &mut self,
        pixels: I,
    ) -> Result<(), Infallible> {
        for Pixel(point, colour) in pixels {
            if (0..128).contains(&point.x) && (0..64).contains(&point.y) {
                self.0[(point.y * 128 + point.x) as usize] = colour.is_on();
            }
        }
        Ok(())
    }
}

fn assert_shows(info: &'static BuildInfo, lines: [&str; 5]) {
    let mut actual = Screen::new();
    AboutScreen::new(info).draw(&mut actual).unwrap();

    let mut expected = Screen::new();
    for (index, line) in lines.into_iter().enumerate() {
        let top = Point::new(0, index as i32 * LINE_HEIGHT as i32);
        let area = Rectangle::new(top, Size::new(128, LINE_HEIGHT));
        draw_message_screen_no_reformat(&mut expected.cropped(&area), line, Alignment::Left)
            .unwrap();
    }
    assert!(
        actual == expected,
        "expected:\n{}\nactual:\n{}",
        expected.picture(),
        actual.picture()
    );
}

#[test]
#[req("SET-12")]
fn shows_build_details() {
    assert_shows(
        &BUILD_INFO,
        [
            "coaster v1.2.3",
            "Commit: abc1234",
            "Tag: v1.2.3",
            "License: GPL-3.0",
            "Repository: https://e", // 21 characters fit, the rest scrolls
        ],
    );
}

#[test]
#[req("SET-12")]
fn shows_untagged_build_with_local_changes() {
    assert_shows(
        &BuildInfo {
            git_version: Some("abc1234"),
            git_dirty: Some(true),
            ..BUILD_INFO
        },
        [
            "coaster v1.2.3",
            "Commit: abc1234+",
            "No tag",
            "License: GPL-3.0",
            "Repository: https://e",
        ],
    );
}

#[test]
#[req("SET-12")]
fn shows_build_without_git_details() {
    assert_shows(
        &BuildInfo {
            git_version: None,
            git_commit_hash_short: None,
            git_dirty: None,
            ..BUILD_INFO
        },
        [
            "coaster v1.2.3",
            "Commit: unknown+",
            "",
            "License: GPL-3.0",
            "Repository: https://e",
        ],
    );
}
