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

//! Asks git for the tags of the built commit. A file of its own, so that a test on a computer can use it too.

use std::path::Path;
use std::process::Command;

/// The names of all the tags on the commit that is checked out, with spaces between them. Not those of earlier commits.
/// `None` if git cannot tell.
pub fn tags_on_head(folder: &Path) -> Option<String> {
    let tags = git(folder, &["tag", "--points-at", "HEAD"])?;
    Some(tags.lines().collect::<Vec<_>>().join(" "))
}

/// Variables that choose the repository or a part of it. Git sets some of them for hooks, and they would override the
/// folder.
const REPOSITORY_VARIABLES: [&str; 9] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
    "GIT_SHALLOW_FILE",
    "GIT_GRAFT_FILE",
];

/// The output of a git command on the repository that the folder is in, or `None` if it fails.
pub fn git(folder: &Path, args: &[&str]) -> Option<String> {
    let mut command = Command::new("git");
    for variable in REPOSITORY_VARIABLES {
        command.env_remove(variable);
    }
    let output = command.arg("-C").arg(folder).args(args).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| text.trim_end().to_string())
}
