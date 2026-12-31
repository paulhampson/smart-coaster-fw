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

//! This build script copies the `memory.x` file from the crate root into
//! a directory where the linker can always find it at build time.
//! For many projects this is optional, as the linker always searches the
//! project root directory -- wherever `Cargo.toml` is. However, if you
//! are using a workspace or have a more complicated build setup, this
//! build script becomes required.
//!
//! It also records the details of the build for the About screen.

use std::env;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

mod git_tags;

fn main() {
    built::write_built_file().expect("Failed to acquire build-time information");
    record_git_tags();

    // Put linker files in our output directory and ensure they're
    // on the linker search path.
    let out = &PathBuf::from(env::var_os("OUT_DIR").unwrap());
    File::create(out.join("memory.x"))
        .unwrap()
        .write_all(include_bytes!("memory.x"))
        .unwrap();
    File::create(out.join("memory_common.x"))
        .unwrap()
        .write_all(include_bytes!("../memory_common.x"))
        .unwrap();
    println!("cargo:rustc-link-search={}", out.display());

    println!("cargo:rustc-link-arg-bins=--nmagic");
    println!("cargo:rustc-link-arg-bins=-Tlink.x");
    println!("cargo:rustc-link-arg-bins=-Tdefmt.x");
    // println!("cargo:rustc-link-arg-bins=-Tlink-rp.x");
}

/// Records the tags on the built commit, and runs this script again when they or the commit change.
fn record_git_tags() {
    let folder = Path::new(".");
    if let Some(tags) = git_tags::tags_on_head(folder) {
        println!("cargo:rustc-env=BUILD_GIT_TAGS={tags}");
    }

    // Naming any file turns off Cargo's own check of this folder, so the folder is named too
    println!("cargo:rerun-if-changed=.");
    println!("cargo:rerun-if-changed=../memory_common.x");
    // `HEAD` does not change with a commit on a branch, but its log does
    for name in ["HEAD", "logs/HEAD", "packed-refs", "refs/tags"] {
        let path = git_tags::git(folder, &["rev-parse", "--git-path", name]);
        // Cargo would run this script on every build for a file that does not exist
        if let Some(path) = path.filter(|path| Path::new(path).exists()) {
            println!("cargo:rerun-if-changed={path}");
        }
    }
}
