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

//! Checks the versions of the package and of the released parts, as docs/RELEASE_PROCESS.md describes.

use smartcoaster_messages::custom_data_types::VersionNumber;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;

const PACKAGE_VERSION_PATH: &str = "PACKAGE_VERSION";

/// The crates that have a version of their own in a release.
const PARTS: [&str; 3] = [
    "smartcoaster-application",
    "smartcoaster-bootloader",
    "firmware-loader-cli",
];

/// The last number of a development version. No release has it.
const DEVELOPMENT_PATCH: u16 = 999;

/// What the checks need to know about one part.
struct Part {
    name: &'static str,
    version: String,
    /// Its version in the last full release, if it was in that release
    released: Option<String>,
    /// Whether its files, or those of a crate that it uses, differ from the last full release
    changed: bool,
    /// The tag of an alpha, beta or release candidate that had this version of the part, but with other files
    used_by: Option<String>,
}

struct Versions<'a> {
    package: &'a str,
    /// The version of the last full release
    last_release: &'a str,
    parts: &'a [Part],
    /// Whether another commit has the tag of the package version
    released_elsewhere: bool,
    /// The tag of the full release that the package version comes before, if there is one already
    final_release: Option<&'a str>,
    /// The release tag that is being built
    tag: Option<&'a str>,
}

/// `tag` is the release tag that is being built, if any.
pub fn run(tag: Option<&str>) -> Result<(), String> {
    let package = read(PACKAGE_VERSION_PATH)?.trim().to_string();
    if VersionNumber::from_text(&package).is_none() {
        return Err(format!(
            "{PACKAGE_VERSION_PATH} does not hold a version: {package}"
        ));
    }
    let tags = git(&["tag", "--list", "v*"])?;
    let last_release = last_full_release(&tags, &package)
        .ok_or("No tag of an earlier full release was found. Fetch the tags: git fetch --tags")?;

    let mut parts = Vec::new();
    for name in PARTS {
        let manifest = format!("{name}/Cargo.toml");
        let released = git(&["show", &format!("{last_release}:{manifest}")]).ok();
        let version = manifest_version(&read(&manifest)?)?;
        parts.push(Part {
            name,
            released: released
                .map(|manifest| manifest_version(&manifest))
                .transpose()?,
            changed: has_changed(name, &last_release)?,
            used_by: tag_with_other_files(name, &version, tags_before_final(&tags))?,
            version,
        });
    }

    let problems = problems(&Versions {
        package: &package,
        last_release: last_release.trim_start_matches('v'),
        parts: &parts,
        released_elsewhere: is_tag_of_another_commit(&format!("v{package}"))?,
        final_release: final_release(&tags, &package),
        tag,
    });
    if !problems.is_empty() {
        return Err(format!(
            "The versions are wrong:\n- {}\nSee docs/RELEASE_PROCESS.md",
            problems.join("\n- ")
        ));
    }

    println!("package: {package}, after {last_release}");
    for part in parts {
        println!("{}: {}", part.name, part.version);
    }
    println!("✓ The versions are right");
    Ok(())
}

fn problems(versions: &Versions) -> Vec<String> {
    let named = || {
        let parts = versions.parts.iter();
        std::iter::once(("package", versions.package))
            .chain(parts.map(|part| (part.name, part.version.as_str())))
    };

    let wrong_form = named().filter(|(_, version)| !has_right_form(version));
    let mut problems: Vec<_> = wrong_form
        .map(|(name, version)| {
            format!(
                "{name} has version {version}, which is neither a release version, such as 2026.2.0 or 2026.2.0-rc1, \
                 nor a development version, such as 2026.2.999-dev"
            )
        })
        .collect();
    if !problems.is_empty() {
        return problems;
    }

    let in_development = named().filter(|(_, version)| is_development(version));
    let in_development: Vec<_> = in_development.map(|(name, _)| name).collect();
    if !in_development.is_empty() && in_development.len() != named().count() {
        problems.push(format!(
            "only some have a development version: {}",
            in_development.join(", ")
        ));
    }

    let package = versions.package;
    if !package.contains('-') {
        for part in versions.parts {
            // The check above reports development versions
            if part.version.contains('-') && !is_development(&part.version) {
                problems.push(format!(
                    "the package has the version of a full release, {package}, but {} has version {}",
                    part.name, part.version
                ));
            }
        }
    }

    if is_behind(package, versions.last_release) {
        problems.push(format!(
            "the package has version {package}, which is behind the last full release, {}",
            versions.last_release
        ));
    }
    // The last full release has lower numbers than a package that is not for development, so this is not seen above
    if let Some(tag) = versions.final_release {
        problems.push(format!(
            "the package has version {package}, but its full release {tag} exists already"
        ));
    }
    for part in versions.parts {
        if let Some(released) = &part.released
            && is_behind(&part.version, released)
        {
            problems.push(format!(
                "{} has version {}, which is behind {released} in the last full release",
                part.name, part.version
            ));
        }
    }

    if versions.released_elsewhere {
        problems.push(format!(
            "v{package} is already the tag of another commit. Set the development versions"
        ));
    }

    for part in versions.parts {
        if part.changed && part.released.as_ref() == Some(&part.version) {
            problems.push(format!(
                "{} has changed since the last full release, but still has version {}",
                part.name, part.version
            ));
        }
        if let Some(tag) = &part.used_by {
            problems.push(format!(
                "{} has changed since {tag}, but still has version {}",
                part.name, part.version
            ));
        }
    }

    if let Some(tag) = versions.tag {
        if tag.strip_prefix('v') != Some(package) {
            problems.push(format!(
                "the tag is {tag}, but the package version is {package}"
            ));
        } else if is_development(package) {
            problems.push(format!(
                "the tag {tag} is for a development version, which cannot be released"
            ));
        }
    }
    problems
}

fn has_right_form(text: &str) -> bool {
    VersionNumber::from_text(text).is_some_and(|version| {
        let right_patch = match version.suffix() {
            "dev" => version.patch() == DEVELOPMENT_PATCH,
            _ => version.patch() < DEVELOPMENT_PATCH,
        };
        // Written in another way, such as 01.2.3, it would not match a tag
        right_patch && version.to_string() == text
    })
}

fn numbers(version: &VersionNumber) -> (u16, u16, u16) {
    (version.major(), version.minor(), version.patch())
}

/// Whether a version comes before one that a full release had. With the same numbers, a suffix comes before none.
fn is_behind(version: &str, released: &str) -> bool {
    match (
        VersionNumber::from_text(version),
        VersionNumber::from_text(released),
    ) {
        (Some(version), Some(released)) => {
            let (own, other) = (numbers(&version), numbers(&released));
            own < other || own == other && !version.suffix().is_empty()
        }
        _ => false,
    }
}

fn is_development(version: &str) -> bool {
    version.ends_with("-dev")
}

fn read(path: impl AsRef<Path>) -> Result<String, String> {
    let path = path.as_ref();
    fs::read_to_string(path).map_err(|e| format!("Could not read {}: {e}", path.display()))
}

/// The output of a git command, or its error message.
fn git(args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .args(args)
        .output()
        .map_err(|e| format!("Could not run git: {e}"))?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        return Err(format!("git {} failed: {error}", args.join(" ")));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The package's own version in the text of a `Cargo.toml`. It is the only one at the start of a line.
pub fn manifest_version(manifest: &str) -> Result<String, String> {
    manifest
        .lines()
        .find_map(|line| line.strip_prefix("version = "))
        .map(|value| value.trim().trim_matches('"').to_string())
        .ok_or_else(|| "A Cargo.toml has no version".to_string())
}

fn is_tag_of_another_commit(tag: &str) -> Result<bool, String> {
    let commit = format!("refs/tags/{tag}^{{commit}}");
    match git(&["rev-parse", "--quiet", "--verify", &commit]) {
        Ok(tagged) => Ok(tagged != git(&["rev-parse", "HEAD"])?),
        Err(_) => Ok(false),
    }
}

/// The tags of alphas, betas and release candidates, from a list with one tag on each line.
fn tags_before_final(tags: &str) -> impl Iterator<Item = &str> {
    tags.lines()
        .filter(|tag| tag.strip_prefix('v').is_some_and(is_before_final))
}

/// Whether this is the version of an alpha, beta or release candidate.
fn is_before_final(version: &str) -> bool {
    has_right_form(version) && version.contains('-') && !is_development(version)
}

/// The tag of the full release with the same numbers as an alpha, beta or release candidate.
fn final_release<'a>(tags: &'a str, package: &str) -> Option<&'a str> {
    let (version, _) = package
        .split_once('-')
        .filter(|_| is_before_final(package))?;
    tags.lines()
        .find(|tag| tag.strip_prefix('v') == Some(version))
}

/// The first of these tags at which a part had this version, but other files than now.
fn tag_with_other_files<'a>(
    part: &str,
    version: &str,
    tags: impl Iterator<Item = &'a str>,
) -> Result<Option<String>, String> {
    for tag in tags {
        // A part that did not exist yet had no version
        let Ok(manifest) = git(&["show", &format!("{tag}:{part}/Cargo.toml")]) else {
            continue;
        };
        if manifest_version(&manifest)? == version && has_changed(part, tag)? {
            return Ok(Some(tag.to_string()));
        }
    }
    Ok(None)
}

/// The tag of the last full release, from a list with one tag on each line: the newest one for a development version,
/// and the newest one before a release version, so that an older release can still get a fix.
fn last_full_release(tags: &str, package: &str) -> Option<String> {
    let before = numbers(&VersionNumber::from_text(package)?);
    tags.lines()
        .filter_map(|tag| Some((VersionNumber::from_text(tag.strip_prefix('v')?)?, tag)))
        .filter(|(version, _)| version.suffix().is_empty())
        .filter(|(version, _)| is_development(package) || numbers(version) < before)
        .max_by_key(|(version, _)| numbers(version))
        .map(|(_, tag)| tag.to_string())
}

fn has_changed(part: &str, since: &str) -> Result<bool, String> {
    let mut folders = BTreeSet::new();
    add_folders(part, &mut folders, &|folder| {
        read(Path::new(folder).join("Cargo.toml"))
    })?;
    // Both memory.x files include this one
    let paths = folders
        .iter()
        .map(String::as_str)
        .chain(["memory_common.x"]);

    let mut args = vec!["diff", "--name-only", since, "--"];
    args.extend(paths);
    Ok(!git(&args)?.is_empty())
}

/// Adds the folder of a crate, and those of the crates in this repository that it is built with.
fn add_folders(
    folder: &str,
    folders: &mut BTreeSet<String>,
    manifest: &impl Fn(&str) -> Result<String, String>,
) -> Result<(), String> {
    if !folders.insert(folder.to_string()) {
        return Ok(());
    }
    let mut is_built_with = false;
    for line in manifest(folder)?.lines() {
        if line.starts_with('[') {
            is_built_with = line.contains("dependencies") && !line.contains("dev-dependencies");
        } else if is_built_with
            && let Some((_, path)) = line.split_once("path = \"../")
            && let Some((other, _)) = path.split_once('"')
        {
            add_folders(other, folders, manifest)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &'static str, version: &str) -> Part {
        Part {
            name,
            version: version.into(),
            released: Some("0.4.0".into()),
            changed: true,
            used_by: None,
        }
    }

    fn check(package: &str, parts: &[Part], tag: Option<&str>) -> Vec<String> {
        problems(&Versions {
            package,
            last_release: "2026.1.0",
            parts,
            released_elsewhere: false,
            final_release: None,
            tag,
        })
    }

    fn assert_one_problem(problems: Vec<String>, text: &str) {
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains(text), "{problems:?}");
    }

    #[test]
    fn accepts_development_versions() {
        let parts = [
            part("app", "0.4.999-dev"),
            part("bootloader", "0.4.999-dev"),
        ];
        assert_eq!(check("2026.1.999-dev", &parts, None), [""; 0]);
    }

    #[test]
    fn accepts_a_release_with_and_without_its_tag() {
        let unchanged = Part {
            changed: false,
            ..part("bootloader", "0.4.0")
        };
        let parts = [part("app", "0.5.0"), unchanged];
        for tag in [None, Some("v2026.2.0")] {
            assert_eq!(check("2026.2.0", &parts, tag), [""; 0]);
        }
    }

    #[test]
    fn accepts_a_release_before_the_final_one() {
        for suffix in ["alpha", "beta", "rc1", "rc999"] {
            let package = format!("2026.2.0-{suffix}");
            let parts = [part("app", &format!("0.5.0-{suffix}"))];
            let tag = format!("v{package}");
            assert_eq!(check(&package, &parts, Some(&tag)), [""; 0]);
        }
    }

    #[test]
    fn refuses_versions_of_the_wrong_form() {
        for version in [
            "0.5",
            "0.5.0-test",
            "00.5.0",
            "0.5.999",
            "0.5.0-dev",
            "0.5.999-rc1",
            "0.5.1000",
        ] {
            assert_one_problem(check("2026.2.0", &[part("app", version)], None), version);
            assert_one_problem(check(version, &[], None), version);
        }
    }

    #[test]
    fn refuses_development_and_release_versions_together() {
        let development = [part("app", "0.4.999-dev"), part("bootloader", "0.5.0")];
        for package in ["2026.1.999-dev", "2026.2.0"] {
            assert_one_problem(check(package, &development, None), "development");
        }
        let parts = [part("app", "0.4.999-dev")];
        assert_one_problem(check("2026.2.0", &parts, None), "development");
    }

    #[test]
    fn refuses_a_part_from_before_the_final_one_in_a_full_release() {
        for version in ["0.5.0-alpha", "0.5.0-beta", "0.5.0-rc1"] {
            let parts = [part("app", version), part("bootloader", "0.5.0")];
            assert_one_problem(check("2026.2.0", &parts, Some("v2026.2.0")), version);
            assert_eq!(check("2026.2.0-rc1", &parts, None), [""; 0]);
        }
    }

    #[test]
    fn refuses_versions_that_are_behind_the_last_full_release() {
        let current = [part("app", "0.4.999-dev")];
        assert_one_problem(check("2025.9.999-dev", &current, None), "2025.9.999-dev");

        assert_one_problem(
            check("2026.1.999-dev", &[part("app", "0.3.999-dev")], None),
            "0.3.999-dev",
        );
        for version in ["0.3.5", "0.4.0-rc1"] {
            let parts = [part("app", version)];
            assert_one_problem(check("2026.2.0-rc1", &parts, None), version);
        }
    }

    #[test]
    fn refuses_a_package_version_that_was_released_from_another_commit() {
        let problems = problems(&Versions {
            package: "2026.2.0",
            last_release: "2026.1.0",
            parts: &[part("app", "0.5.0")],
            released_elsewhere: true,
            final_release: None,
            tag: None,
        });
        assert_one_problem(problems, "v2026.2.0");
    }

    #[test]
    fn refuses_a_candidate_for_a_full_release_that_exists() {
        for suffix in ["alpha", "beta", "rc2"] {
            let problems = problems(&Versions {
                package: &format!("2026.2.0-{suffix}"),
                last_release: "2026.1.0",
                parts: &[part("app", &format!("0.5.0-{suffix}"))],
                released_elsewhere: false,
                final_release: Some("v2026.2.0"),
                tag: None,
            });
            assert_one_problem(problems, "v2026.2.0 ");
        }
    }

    #[test]
    fn finds_the_full_release_that_a_candidate_comes_before() {
        let tags = "v2026.1.0\nv2026.2.0-rc1\nv2026.2.0\nv2026.3.0\nv2026.4.0-rc1\n";
        for (package, release) in [
            ("2026.2.0-alpha", Some("v2026.2.0")),
            ("2026.2.0-beta", Some("v2026.2.0")),
            ("2026.2.0-rc2", Some("v2026.2.0")),
            // A fix to an older release
            ("2026.2.1-rc1", None),
            ("2026.2.1", None),
            ("2026.4.0-rc2", None),
            // The full release itself, and development
            ("2026.2.0", None),
            ("2026.3.999-dev", None),
        ] {
            assert_eq!(final_release(tags, package), release, "{package}");
        }
    }

    #[test]
    fn refuses_a_changed_part_with_its_released_version() {
        let parts = [part("app", "0.5.0"), part("bootloader", "0.4.0")];
        assert_one_problem(check("2026.2.0", &parts, None), "bootloader");
    }

    #[test]
    fn refuses_a_version_that_a_release_before_the_final_one_used_for_other_code() {
        for (package, version) in [("2026.2.0-rc2", "0.5.0-rc1"), ("2026.2.0", "0.5.0")] {
            let used = Part {
                used_by: Some("v2026.2.0-rc1".into()),
                ..part("app", version)
            };
            assert_one_problem(check(package, &[used], None), "v2026.2.0-rc1");
        }
    }

    #[test]
    fn finds_the_tags_from_before_a_final_release() {
        let tags = "v0.3.0\nv2026.2.0-alpha\nv2026.2.0-beta\nv2026.2.0-rc12\nv2026.2.0\n\
                    v2026.2.999-dev\nv2026.3.0-test\nvnext\n";
        assert_eq!(
            Vec::from_iter(tags_before_final(tags)),
            ["v2026.2.0-alpha", "v2026.2.0-beta", "v2026.2.0-rc12"]
        );
    }

    #[test]
    fn accepts_a_part_that_was_not_in_the_last_release() {
        let new = Part {
            released: None,
            ..part("tool", "0.4.0")
        };
        assert_eq!(check("2026.2.0", &[new], None), [""; 0]);
    }

    #[test]
    fn refuses_a_tag_that_is_not_the_package_version() {
        let parts = [part("app", "0.5.0")];
        for tag in ["v2026.2.1", "v2026.2.0-rc1", "2026.2.0", "v0.5.0"] {
            assert_one_problem(check("2026.2.0", &parts, Some(tag)), tag);
        }
    }

    #[test]
    fn refuses_a_tag_of_a_development_version() {
        let parts = [part("app", "0.4.999-dev")];
        let problems = check("2026.1.999-dev", &parts, Some("v2026.1.999-dev"));
        assert_one_problem(problems, "development");
    }

    #[test]
    fn finds_the_last_full_release() {
        let tags =
            "v0.3.0\nv2026.1.0\nv2026.10.0\nv2026.2.0\nv2026.2.0-rc1\nv2026.3.0-beta\nvnext\n";
        for (package, release) in [
            // Development follows the newest one, also if its version was not raised
            ("2026.1.999-dev", Some("v2026.10.0")),
            ("2026.2.0-rc2", Some("v2026.1.0")),
            ("2026.2.0", Some("v2026.1.0")),
            ("2026.3.0", Some("v2026.2.0")),
            ("2026.10.999-dev", Some("v2026.10.0")),
            ("0.3.0", None),
        ] {
            let found = last_full_release(tags, package);
            assert_eq!(found.as_deref(), release, "{package}");
        }
    }

    #[test]
    fn finds_the_crates_that_a_part_is_built_with() {
        let manifest = |folder: &str| {
            Ok(match folder {
                "app" => {
                    "[package]\nversion = \"1.0.0\"\n[dependencies]\ncore = { path = \"../core\" }\n\
                     other = \"1.0\"\n[build-dependencies]\ngen = { version = \"1\", path = \"../gen\" }\n\
                     [dev-dependencies]\ntests = { path = \"../tests\" }\n"
                }
                "core" => "[dependencies.messages]\npath = \"../messages\"\n",
                "gen" | "messages" => "[package]\n",
                other => return Err(format!("{other} is not needed")),
            }
            .to_string())
        };
        let mut folders = BTreeSet::new();
        add_folders("app", &mut folders, &manifest).unwrap();
        assert_eq!(Vec::from_iter(folders), ["app", "core", "gen", "messages"]);
    }
}
