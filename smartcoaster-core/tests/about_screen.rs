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
use embassy_futures::block_on;
use embedded_graphics::Pixel;
use embedded_graphics::draw_target::{DrawTarget, DrawTargetExt};
use embedded_graphics::geometry::{OriginDimensions, Point, Size};
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::primitives::Rectangle;
use embedded_graphics::text::Alignment;
use smartcoaster_core::hmi::messaging::UiActionChannel;
use smartcoaster_core::hmi::screens::settings_screens::about::{AboutScreen, BuildInfo};
use smartcoaster_core::hmi::screens::{UiDrawer, UiInput, UiInputHandler};
use smartcoaster_shared_utils::screen_text::draw_message_screen_no_reformat;
use smartcoaster_test_macros::req;
use std::fs;
use std::path::Path;

#[path = "../../smartcoaster-application/git_tags.rs"]
mod git_tags;

const LINE_HEIGHT: u32 = 10;
/// The arrows have the column to the right of the text.
const TEXT_WIDTH: u32 = 120;

const BUILD_INFO: BuildInfo = BuildInfo {
    package_version: "2026.2.0",
    version: "1.2.3",
    bootloader_version: Some("0.5.0"),
    repository: "https://example.com/repository",
    license: "GPL-3.0",
    git_tags: Some("v2026.2.0"),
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

const UP: [&str; 4] = ["...#...", "..###..", ".#####.", "#######"];
const DOWN: [&str; 4] = ["#######", ".#####.", "..###..", "...#..."];
/// The arrows are beside the first and last rows.
const UP_TOP: usize = 2;
const DOWN_TOP: usize = 54;

/// Where the list is, as the arrows show it.
#[derive(Clone, Copy, PartialEq)]
enum List {
    AtTop,
    AtBottom,
}

fn draw(screen: &AboutScreen) -> Screen {
    let mut actual = Screen::new();
    screen.draw(&mut actual).unwrap();
    actual
}

fn assert_screen(actual: Screen, lines: [&str; 6], list: List) {
    let mut expected = Screen::new();
    for (index, line) in lines.into_iter().enumerate() {
        let top = Point::new(0, index as i32 * LINE_HEIGHT as i32);
        let area = Rectangle::new(top, Size::new(TEXT_WIDTH, LINE_HEIGHT));
        draw_message_screen_no_reformat(&mut expected.cropped(&area), line, Alignment::Left)
            .unwrap();
    }
    let (arrow, top) = match list {
        List::AtTop => (DOWN, DOWN_TOP),
        List::AtBottom => (UP, UP_TOP),
    };
    for (y, row) in arrow.iter().enumerate() {
        for (x, pixel) in row.bytes().enumerate() {
            expected.0[(top + y) * 128 + 121 + x] = pixel == b'#';
        }
    }
    assert!(
        actual == expected,
        "expected:\n{}\nactual:\n{}",
        expected.picture(),
        actual.picture()
    );
}

fn assert_opens_with(info: &'static BuildInfo, lines: [&str; 6]) {
    assert_screen(draw(&AboutScreen::new(info)), lines, List::AtTop);
}

#[test]
#[req("SET-12")]
fn shows_build_details() {
    assert_opens_with(
        &BUILD_INFO,
        [
            "Pkg: 2026.2.0",
            "App: 1.2.3",
            "Boot: 0.5.0",
            "Commit: abc1234",
            "Tag: v2026.2.0",
            "License: GPL-3.0",
        ],
    );
}

#[test]
#[req("SET-12")]
fn shows_untagged_build_with_local_changes() {
    assert_opens_with(
        &BuildInfo {
            package_version: "2026.1.999-dev",
            version: "1.2.999-dev",
            bootloader_version: Some("0.4.999-dev"),
            git_tags: Some(""),
            git_dirty: Some(true),
            ..BUILD_INFO
        },
        [
            "Pkg: 2026.1.999-dev",
            "App: 1.2.999-dev",
            "Boot: 0.4.999-dev",
            "Commit: abc1234+",
            "No tag",
            "License: GPL-3.0",
        ],
    );
}

#[test]
#[req("SET-12")]
fn shows_build_without_git_details_or_bootloader_version() {
    assert_opens_with(
        &BuildInfo {
            bootloader_version: None,
            git_tags: None,
            git_commit_hash_short: None,
            git_dirty: None,
            ..BUILD_INFO
        },
        [
            "Pkg: 2026.2.0",
            "App: 1.2.3",
            "Boot: unknown",
            "Commit: unknown+",
            "",
            "License: GPL-3.0",
        ],
    );
}

/// The row of the `Tag` line
fn assert_tag_line(info: &'static BuildInfo, tag_line: &str) {
    assert_opens_with(
        info,
        [
            "Pkg: 2026.2.0",
            "App: 1.2.3",
            "Boot: 0.5.0",
            "Commit: abc1234",
            tag_line,
            "License: GPL-3.0",
        ],
    );
}

#[test]
#[req("SET-12")]
fn shows_only_the_release_tag_of_the_package_version() {
    for (tags, tag_line) in [
        ("v2026.2.0", "Tag: v2026.2.0"),
        ("v2026.2.0 web-interface-v2026.2.0", "Tag: v2026.2.0"),
        ("trial v2026.2.0", "Tag: v2026.2.0"),
        ("", "No tag"),
        ("web-interface-v2026.2.0", "No tag"),
        ("v2026.1.0 v2026.2.0-rc1", "No tag"),
        // As `git describe` names a commit after a tag
        ("v2026.2.0-57-gabc1234", "No tag"),
    ] {
        let info = BuildInfo {
            git_tags: Some(tags),
            ..BUILD_INFO
        };
        assert_tag_line(Box::leak(Box::new(info)), tag_line);
    }
}

/// Asks git as the application's build script does.
#[test]
#[req("SET-12")]
fn shows_a_tag_only_in_a_build_of_the_commit_that_has_it() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("about-screen-tags");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let git = |args: &[&str]| {
        let identity = ["-c", "user.name=Test", "-c", "user.email=test@example.com"];
        let unsigned = ["-c", "commit.gpgSign=false", "-c", "tag.gpgSign=false"];
        let args = [&identity, &unsigned, args].concat();
        git_tags::git(&folder, &args).unwrap_or_else(|| panic!("git {args:?} failed"));
    };
    let assert_built_with = |tag_line: &str| {
        let tags = git_tags::tags_on_head(&folder).expect("git gives the tags");
        let info = BuildInfo {
            git_tags: Some(tags.leak()),
            ..BUILD_INFO
        };
        assert_tag_line(Box::leak(Box::new(info)), tag_line);
    };
    let commit = ["commit", "--quiet", "--allow-empty", "--message=Test"];

    git(&["init", "--quiet"]);
    git(&commit);
    assert_built_with("No tag");
    git(&["tag", "v2026.2.0"]);
    assert_built_with("Tag: v2026.2.0");
    git(&[
        "tag",
        "--annotate",
        "--message=Test",
        "web-interface-v2026.2.0",
    ]);
    assert_built_with("Tag: v2026.2.0");
    git(&commit);
    assert_built_with("No tag");
}

/// The longest version that the release process allows.
#[test]
#[req("SET-12")]
fn the_longest_package_version_fits_without_scrolling() {
    let info: &'static BuildInfo = &BuildInfo {
        package_version: "2026.10.0-rc999",
        ..BUILD_INFO
    };
    let mut screen = AboutScreen::new(info);
    let before = draw(&screen);
    screen.update_pre_draw_actions(&before);
    assert!(draw(&screen) == before);
}

#[test]
#[req("SET-12", "SET-01")]
fn the_list_moves_and_stops_at_each_end() {
    let actions: &UiActionChannel = Box::leak(Box::new(UiActionChannel::new()));
    let publisher = actions.publisher().unwrap();
    let mut screen = AboutScreen::new(&BUILD_INFO);
    let mut turn = |input: UiInput| {
        block_on(screen.ui_input_handler(input, &publisher));
        draw(&screen)
    };
    let top = [
        "Pkg: 2026.2.0",
        "App: 1.2.3",
        "Boot: 0.5.0",
        "Commit: abc1234",
        "Tag: v2026.2.0",
        "License: GPL-3.0",
    ];
    let bottom = [
        "App: 1.2.3",
        "Boot: 0.5.0",
        "Commit: abc1234",
        "Tag: v2026.2.0",
        "License: GPL-3.0",
        "Repository: https://", // 20 characters fit, the rest scrolls
    ];

    assert_screen(turn(UiInput::EncoderCounterClockwise), top, List::AtTop);
    for _ in 0..10 {
        assert_screen(turn(UiInput::EncoderClockwise), bottom, List::AtBottom);
    }
    for _ in 0..3 {
        assert_screen(turn(UiInput::EncoderCounterClockwise), top, List::AtTop);
    }
}
