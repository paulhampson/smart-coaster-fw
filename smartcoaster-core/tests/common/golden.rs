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

//! Compares screens with their reference images in `tests/golden`. `cargo xtask update-golden` rewrites the images.

use super::png::Image;
use smartcoaster_core::hmi::display_recorder::{Frame, HEIGHT, WIDTH};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fs};

const UPDATE: &str = "UPDATE_GOLDEN";

const BLACK: [u8; 3] = [0, 0, 0];
const WHITE: [u8; 3] = [255, 255, 255];
const RED: [u8; 3] = [255, 60, 60];
const GREEN: [u8; 3] = [60, 220, 60];

/// The screens of one group. Each has a reference image, `tests/golden/<group>/<name>.png`.
pub struct Golden {
    group: &'static str,
    screens: BTreeMap<String, Vec<u8>>,
}

impl Golden {
    pub fn new(group: &'static str) -> Self {
        Self {
            group,
            screens: BTreeMap::new(),
        }
    }

    pub fn add(&mut self, name: impl Into<String>, frame: &Frame) {
        self.add_pixels(name, pixels(frame));
    }

    pub fn add_pixels(&mut self, name: impl Into<String>, pixels: Vec<u8>) {
        let name = name.into();
        let earlier = self.screens.insert(name.clone(), pixels);
        assert!(earlier.is_none(), "there are two screens named {name}");
    }

    /// Fails if any screen differs from its image, has no image, or if an image has no screen. Lists them all.
    pub fn check(self) {
        let references = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden")
            .join(self.group);
        let output = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("golden-failures")
            .join(self.group);
        if env::var_os(UPDATE).is_some() {
            assert!(env::var_os("CI").is_none(), "CI must not change references");
            self.update(&references);
            return;
        }

        let _ = fs::remove_dir_all(&output);
        let problems = self.problems(&references, &output);
        assert!(
            problems.is_empty(),
            "{}\nImages are in {}\nIf the change is intended, run `cargo xtask update-golden` and check each image.",
            problems.join("\n"),
            output.display()
        );
    }

    pub fn update(&self, references: &Path) {
        fs::create_dir_all(references).unwrap();
        for unused in self.unused(references) {
            fs::remove_file(unused).unwrap();
        }
        for (name, screen) in &self.screens {
            fs::write(references.join(name).with_extension("png"), to_png(screen)).unwrap();
        }
    }

    pub fn problems(&self, references: &Path, output: &Path) -> Vec<String> {
        let mut problems = Vec::new();
        for (name, actual) in &self.screens {
            let reference = fs::read(references.join(name).with_extension("png")).ok();
            if reference.as_ref() == Some(&to_png(actual)) {
                continue;
            }
            let save = |kind, png: &[u8]| {
                fs::create_dir_all(output).unwrap();
                fs::write(output.join(format!("{name}-{kind}.png")), png).unwrap();
            };
            save("actual", &to_png(actual));
            let Some(reference) = reference else {
                problems.push(format!("{name}: has no reference image"));
                continue;
            };
            save("expected", &reference);
            let Some(expected) = from_png(&reference) else {
                problems.push(format!("{name}: update-golden did not write its image"));
                continue;
            };
            save("difference", &difference(&expected, actual).to_png());
            let count = expected.iter().zip(actual).filter(|(e, a)| e != a).count();
            problems.push(format!("{name}: {count} pixels differ"));
        }
        for path in self.unused(references) {
            problems.push(format!("{}: no screen uses this image", path.display()));
        }
        problems
    }

    fn unused(&self, references: &Path) -> Vec<PathBuf> {
        let Ok(files) = fs::read_dir(references) else {
            return Vec::new();
        };
        files
            .map(|file| file.unwrap().path())
            .filter(|path| {
                let name = path.file_stem().unwrap().to_str().unwrap();
                !self.screens.contains_key(name)
            })
            .collect()
    }
}

/// 1 for each lit pixel, from left to right, then down.
pub fn pixels(frame: &Frame) -> Vec<u8> {
    (0..WIDTH * HEIGHT)
        .map(|i| frame.is_lit(i % WIDTH, i / WIDTH).into())
        .collect()
}

pub fn to_png(screen: &[u8]) -> Vec<u8> {
    let image = Image {
        width: WIDTH,
        colours: &[BLACK, WHITE],
        pixels: screen.to_vec(),
    };
    image.to_png()
}

/// Reads an image that `to_png` wrote. Any other image gives nothing.
pub fn from_png(png: &[u8]) -> Option<Vec<u8>> {
    const PIXELS_AT: usize = 66;
    const ROW: usize = 1 + WIDTH / 8;
    let rows = png.get(PIXELS_AT..PIXELS_AT + HEIGHT * ROW)?;
    let screen: Vec<u8> = rows
        .chunks(ROW)
        .flat_map(|row| &row[1..])
        .flat_map(|byte| (0..8).rev().map(move |bit| byte >> bit & 1))
        .collect();
    (to_png(&screen) == png).then_some(screen)
}

/// Red pixels should be lit and are not. Green pixels are lit and should not be.
fn difference(expected: &[u8], actual: &[u8]) -> Image<'static> {
    Image {
        width: WIDTH,
        colours: &[BLACK, WHITE, RED, GREEN],
        pixels: expected
            .iter()
            .zip(actual)
            .map(|pair| match pair {
                (0, 0) => 0,
                (1, 1) => 1,
                (1, _) => 2,
                _ => 3,
            })
            .collect(),
    }
}
