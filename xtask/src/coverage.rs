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

//! Checks that every requirement that is built has a test (ST-6 in section 9 of the verification plan).
//!
//! It reads the requirement IDs on the tests as text, and compares them with the tables in the verification plan and
//! with the requirements document.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

const REQUIREMENTS_PATH: &str = "docs/REQUIREMENTS.md";
const PLAN_PATH: &str = "docs/VERIFICATION_PLAN.md";
const WEB_TESTS_FOLDER: &str = "web-interface-tests";

/// In the plan's tables, stands for "no test".
const NONE: &str = "-";

/// A requirement ID on a test.
#[derive(Debug, PartialEq)]
struct Tag {
    id: String,
    /// The test suite that the file belongs to, such as `CT-MON`
    suite: Option<String>,
    /// False if the test is ignored, or is an expected failure
    shows_it_works: bool,
    /// The file, for messages
    file: String,
}

/// A row of the tables in section 9 of the plan.
struct Row<'a> {
    id: &'a str,
    off_device: Vec<&'a str>,
    on_target: &'a str,
}

/// The result of a check that found no problem.
#[derive(Debug, PartialEq)]
struct Coverage {
    tested: usize,
    /// Requirements that only a coaster or a release can show, with what will show them
    not_checked: Vec<(String, String)>,
}

pub fn run() -> Result<(), String> {
    let mut tags = Vec::new();
    let mut problems = Vec::new();
    collect_tags(Path::new("."), &mut tags, &mut problems)?;

    let result = check(&read(REQUIREMENTS_PATH)?, &read(PLAN_PATH)?, &tags);
    problems.extend(result.as_ref().err().into_iter().flatten().cloned());
    match result {
        Ok(coverage) if problems.is_empty() => {
            println!("✓ {} requirements have a test in CI", coverage.tested);
            println!("Not checked yet, because CI cannot show them:");
            for (id, shown_by) in coverage.not_checked {
                println!("  {id}: {shown_by}");
            }
            Ok(())
        }
        _ => Err(problems.join("\n")),
    }
}

fn read(path: impl AsRef<Path>) -> Result<String, String> {
    let path = path.as_ref();
    fs::read_to_string(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))
}

/// Reads the tags of every test in a folder and the folders in it.
fn collect_tags(
    folder: &Path,
    tags: &mut Vec<Tag>,
    problems: &mut Vec<String>,
) -> Result<(), String> {
    let unreadable = |e| format!("Cannot read {}: {e}", folder.display());
    for entry in fs::read_dir(folder).map_err(unreadable)? {
        let entry = entry.map_err(unreadable)?;
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let file = path.strip_prefix(".").unwrap_or(&path).to_string_lossy();

        if entry.file_type().map_err(unreadable)?.is_dir() {
            let built_or_installed = name == "target" || name == "node_modules";
            if !built_or_installed && !name.starts_with('.') {
                collect_tags(&path, tags, problems)?;
            }
        } else if name.ends_with(".rs") {
            match rust_tags(&file, &read(&path)?) {
                Ok(found) => tags.extend(found),
                Err(problem) => problems.push(problem),
            }
        } else if file.starts_with(WEB_TESTS_FOLDER) && name.ends_with(".test.js") {
            tags.extend(web_tags(&file, &read(&path)?));
        }
    }
    Ok(())
}

/// The tags in `#[req(…)]` attributes. The layout is the one that `rustfmt` makes.
fn rust_tags(file: &str, source: &str) -> Result<Vec<Tag>, String> {
    let source = &without_block_comments(source);
    let suite = suite(source);
    let mut tags = Vec::new();
    // The attributes of the next item
    let mut attributes: Vec<String> = Vec::new();

    let mut lines = source.lines().map(str::trim);
    while let Some(line) = lines.next() {
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if line.starts_with("#[") {
            let mut attribute = line.to_string();
            while attribute.contains('(') && !attribute.contains(")]") {
                let Some(more) = lines.next() else { break };
                attribute.push_str(more);
            }
            attributes.push(attribute);
            continue;
        }

        let has = |start: &str| attributes.iter().any(|a| a.starts_with(start));
        if has("#[req(") {
            if !has("#[test]") {
                return Err(format!(
                    "{file}: requirement IDs on something that is not a test: {line}"
                ));
            }
            let shows_it_works = !attributes.iter().any(|a| is_ignored_or_should_fail(a));
            let ids = attributes.iter().filter(|a| a.starts_with("#[req("));
            // The text between quotes is every second piece
            for id in ids.flat_map(|a| a.split('"').skip(1).step_by(2)) {
                tags.push(Tag {
                    id: id.to_string(),
                    suite: suite.clone(),
                    shows_it_works,
                    file: file.to_string(),
                });
            }
        }
        attributes.clear();
    }
    Ok(tags)
}

/// True for `#[ignore]` and `#[should_panic]`, also if a `cfg_attr` adds them only on some computers.
fn is_ignored_or_should_fail(attribute: &str) -> bool {
    let mut words = attribute
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|word| !word.is_empty());
    let is_mark = |word| matches!(word, "ignore" | "should_panic");
    match words.next() {
        Some("cfg_attr") => words.any(is_mark),
        first => first.is_some_and(is_mark),
    }
}

/// Rust source without its block comments. Each string is put on one line, so that no line of its text looks like code.
fn without_block_comments(source: &str) -> String {
    let mut kept = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(next) = rest.chars().next() {
        let after_word = kept.ends_with(|c: char| c.is_alphanumeric() || c == '_');
        let length = if rest.starts_with("//") {
            rest.find('\n').unwrap_or(rest.len())
        } else if rest.starts_with("/*") {
            rest = &rest[block_comment_length(rest)..];
            continue;
        } else if let Some(length) = string_length(rest, after_word) {
            kept.push_str(&rest[..length].replace('\n', " "));
            rest = &rest[length..];
            continue;
        } else {
            char_literal_length(rest).unwrap_or(next.len_utf8())
        };
        kept.push_str(&rest[..length]);
        rest = &rest[length..];
    }
    kept
}

/// The length of the block comment at the start of `text`. A block comment can have others in it.
fn block_comment_length(text: &str) -> usize {
    let mut depth = 0;
    let mut at = 0;
    while at < text.len() {
        if text[at..].starts_with("/*") {
            depth += 1;
            at += 2;
        } else if text[at..].starts_with("*/") {
            depth -= 1;
            at += 2;
            if depth == 0 {
                break;
            }
        } else {
            at += text[at..].chars().next().map_or(1, char::len_utf8);
        }
    }
    at
}

/// The length of the string at the start of `text`, if there is one. A raw string cannot start inside a word.
fn string_length(text: &str, after_word: bool) -> Option<usize> {
    if text.starts_with('"') {
        return Some(quoted_length(text, '"'));
    }
    if after_word {
        return None;
    }
    let raw = text.strip_prefix(['b', 'c']).unwrap_or(text);
    let raw = raw.strip_prefix('r')?;
    let body = raw.trim_start_matches('#');
    let hashes = &raw[..raw.len() - body.len()];
    let body = body.strip_prefix('"')?;
    let end = format!("\"{hashes}");
    let start = text.len() - body.len();
    Some(
        body.find(&end)
            .map_or(text.len(), |at| start + at + end.len()),
    )
}

/// The length of the character at the start of `text`, such as `'"'`, if there is one. `'a` in `&'a str` is not one.
fn char_literal_length(text: &str) -> Option<usize> {
    let body = text.strip_prefix('\'')?;
    let mut characters = body.chars();
    let is_literal = characters.next()? == '\\' || characters.next() == Some('\'');
    is_literal.then(|| quoted_length(text, '\''))
}

/// The length of the quoted text at the start of `text`, with both quotes. A backslash hides the character after it.
fn quoted_length(text: &str, quote: char) -> usize {
    let mut hidden = false;
    for (at, c) in text.char_indices().skip(1) {
        if hidden {
            hidden = false;
        } else if c == '\\' {
            hidden = true;
        } else if c == quote {
            return at + c.len_utf8();
        }
    }
    text.len()
}

/// The tags at the start of the names of web page tests, such as `check('HOST-03: installs a local file', …)`.
fn web_tags(file: &str, source: &str) -> Vec<Tag> {
    let suite = suite(source);
    let mut tags = Vec::new();
    let mut in_comment = false;
    for line in source.lines() {
        in_comment |= line.trim_start().starts_with("/*");
        if in_comment {
            in_comment = !line.contains("*/");
            continue;
        }
        let shows_it_works = line.starts_with("check(");
        if !shows_it_works && !line.starts_with("knownBug(") {
            continue;
        }
        let name = line.split('\'').nth(1).unwrap_or_default();
        let ids = name.split(':').next().unwrap_or_default();
        for id in ids.split(',').map(str::trim).filter(|id| is_id(id)) {
            tags.push(Tag {
                id: id.to_string(),
                suite: suite.clone(),
                shows_it_works,
                file: file.to_string(),
            });
        }
    }
    tags
}

/// The suite named at the start of a line in the comments at the top of a test file, as in `//! CT-MON, in part: …`.
fn suite(source: &str) -> Option<String> {
    source
        .lines()
        .take_while(|line| line.is_empty() || line.starts_with("//"))
        .find_map(|line| {
            let text = line.trim_start_matches(['/', '!']).trim_start();
            let (name, _) = text.split_once([':', ','])?;
            let is_name = name.starts_with(|c: char| c.is_ascii_uppercase())
                && name.bytes().all(|b| b.is_ascii_uppercase() || b == b'-');
            is_name.then(|| name.to_string())
        })
}

/// True for an ID such as `MON-05`.
fn is_id(text: &str) -> bool {
    text.split_once('-').is_some_and(|(area, number)| {
        !area.is_empty()
            && area.bytes().all(|b| b.is_ascii_uppercase())
            && number.len() == 2
            && number.bytes().all(|b| b.is_ascii_digit())
    })
}

/// The cells of each table row in a document.
fn table_rows(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines().filter_map(|line| {
        let row = line.trim().strip_prefix('|')?.strip_suffix('|')?;
        Some(row.split('|').map(str::trim).collect())
    })
}

/// The part of the plan under a heading, up to the next heading of the level `end`.
fn section<'a>(plan: &'a str, heading: &str, end: &str) -> &'a str {
    let Some((_, text)) = plan.split_once(&format!("\n{heading} ")) else {
        return "";
    };
    text.split_once(&format!("\n{end} "))
        .map_or(text, |(section, _)| section)
}

/// Gives each requirement, and whether it is built, or the problem with its row.
fn requirements(document: &str) -> Result<BTreeMap<&str, bool>, Vec<String>> {
    let mut requirements = BTreeMap::new();
    let mut problems = Vec::new();
    for cells in table_rows(document).filter(|cells| is_id(cells[0])) {
        let id = cells[0];
        let built = match cells.get(2) {
            Some(&("Implemented" | "Partial")) => true,
            Some(&("Planned" | "Proposed" | "Deferred")) => false,
            _ => {
                problems.push(format!(
                    "{id}: {REQUIREMENTS_PATH} gives it no known status"
                ));
                continue;
            }
        };
        if requirements.insert(id, built).is_some() {
            problems.push(format!("{id}: more than one row in {REQUIREMENTS_PATH}"));
        }
    }
    if requirements.is_empty() {
        problems.push(format!("No requirements found in {REQUIREMENTS_PATH}"));
    }
    if problems.is_empty() {
        Ok(requirements)
    } else {
        Err(problems)
    }
}

/// Compares the documents and the tags. Gives every problem that it finds.
fn check(requirements_document: &str, plan: &str, tags: &[Tag]) -> Result<Coverage, Vec<String>> {
    let requirements = requirements(requirements_document)?;
    let static_checks: BTreeSet<&str> = table_rows(section(plan, "### 3.1", "###"))
        .map(|cells| cells[0])
        .collect();
    let rows = table_rows(section(plan, "## 9.", "##"))
        .filter(|cells| is_id(cells[0]) && cells.len() == 3)
        .map(|cells| Row {
            id: cells[0],
            off_device: cells[1].split(',').map(str::trim).collect(),
            on_target: cells[2],
        });

    let mut problems = Vec::new();
    let mut not_checked = Vec::new();
    let mut in_plan = BTreeSet::new();

    for row in rows {
        let id = row.id;
        if !in_plan.insert(id) {
            problems.push(format!("{id}: more than one row in {PLAN_PATH}"));
        }
        if !requirements.get(id).is_some_and(|&built| built) {
            problems.push(format!(
                "{id}: has a row in {PLAN_PATH}, but is not Implemented or Partial"
            ));
            continue;
        }

        let tests: Vec<&Tag> = tags.iter().filter(|tag| tag.id == id).collect();
        if row.off_device == [NONE] {
            if let Some(test) = tests.first() {
                problems.push(format!(
                    "{id}: {PLAN_PATH} says that it has no test off the device, but {} has one",
                    test.file
                ));
            }
            if row.on_target.is_empty() || row.on_target == NONE {
                problems.push(format!("{id}: {PLAN_PATH} names nothing that shows it"));
            }
            not_checked.push((id.to_string(), row.on_target.to_string()));
            continue;
        }

        for name in row.off_device {
            let exists = if name.starts_with("ST-") {
                static_checks.contains(name)
            } else {
                tests.iter().any(|test| test.suite.as_deref() == Some(name))
            };
            if !exists {
                problems.push(format!("{id}: no test in {name}, which {PLAN_PATH} names"));
            }
        }
        if !tests.is_empty() && !tests.iter().any(|test| test.shows_it_works) {
            problems.push(format!(
                "{id}: every test is ignored or is an expected failure"
            ));
        }
    }

    for (id, _) in requirements.iter().filter(|(_, built)| **built) {
        if !in_plan.contains(id) {
            problems.push(format!("{id}: is built, but has no row in {PLAN_PATH}"));
        }
    }
    for tag in tags {
        if !requirements.contains_key(tag.id.as_str()) {
            problems.push(format!(
                "{}: is on a test in {}, but not in {REQUIREMENTS_PATH}",
                tag.id, tag.file
            ));
        }
    }

    if problems.is_empty() {
        Ok(Coverage {
            tested: in_plan.len() - not_checked.len(),
            not_checked,
        })
    } else {
        Err(problems)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REQUIREMENTS: &str = "\
| ID | Requirement | Status | Source / note |
|---|---|---|---|
| MON-01 | Counts | Implemented | |
| MON-02 | Resets | Partial | See #1 |
| MON-03 | Asks | Planned | |
| SYS-01 | Runs on the board | Implemented | |
| SYS-05 | CI builds it | Implemented | |
";

    /// A plan with these rows in section 9.
    fn plan(rows: &str) -> String {
        format!(
            "# Plan\n\n### 3.1 L0\n\n| ID | Check |\n|---|---|\n| ST-2 | Build |\n\n### 3.2 L1\n\n| ST-3 | Not here |\n\n\
             ## 9. Requirement coverage\n\n| Requirement | Off device | On target |\n|---|---|---|\n{rows}\n\
             ## 10. Gaps\n\n| MON-03 | CT-MON | - |\n"
        )
    }

    const ROWS: &str = "\
| MON-01 | UT-CALC, CT-MON | HT-04 |
| MON-02 | CT-MON | HT-06 |
| SYS-01 | - | HT-01, HT-02 |
| SYS-05 | ST-2 | - |
";

    fn tag(id: &str, suite: &str) -> Tag {
        Tag {
            id: id.into(),
            suite: Some(suite.into()),
            shows_it_works: true,
            file: "tests/a.rs".into(),
        }
    }

    fn tags() -> Vec<Tag> {
        vec![
            tag("MON-01", "UT-CALC"),
            tag("MON-01", "CT-MON"),
            tag("MON-02", "CT-MON"),
        ]
    }

    /// Checks that there is one problem, and that it starts with `id` and has `text` in it.
    #[track_caller]
    fn assert_problem(result: Result<Coverage, Vec<String>>, id: &str, text: &str) {
        let problems = result.unwrap_err();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with(id), "{problems:?}");
        assert!(problems[0].contains(text), "{problems:?}");
    }

    #[test]
    fn accepts_full_coverage_and_lists_what_needs_a_coaster() {
        assert_eq!(
            check(REQUIREMENTS, &plan(ROWS), &tags()),
            Ok(Coverage {
                tested: 3,
                not_checked: vec![("SYS-01".into(), "HT-01, HT-02".into())],
            })
        );
    }

    #[test]
    fn refuses_a_built_requirement_with_no_row() {
        let rows = ROWS.replace("| SYS-05 | ST-2 | - |\n", "");
        assert_problem(
            check(REQUIREMENTS, &plan(&rows), &tags()),
            "SYS-05",
            "no row",
        );
    }

    #[test]
    fn refuses_a_row_for_a_requirement_that_is_not_built() {
        for id in ["MON-03", "MON-99"] {
            let rows = format!("{ROWS}| {id} | - | HT-01 |\n");
            assert_problem(check(REQUIREMENTS, &plan(&rows), &tags()), id, "not Impl");
        }
    }

    #[test]
    fn refuses_a_suite_that_has_no_test_of_the_requirement() {
        let mut tags = tags();
        tags.remove(0);
        assert_problem(
            check(REQUIREMENTS, &plan(ROWS), &tags),
            "MON-01",
            "no test in UT-CALC",
        );
    }

    #[test]
    fn refuses_a_static_check_that_is_not_in_the_plan() {
        let rows = ROWS.replace("ST-2", "ST-3");
        assert_problem(
            check(REQUIREMENTS, &plan(&rows), &tags()),
            "SYS-05",
            "no test in ST-3",
        );
    }

    #[test]
    fn refuses_a_requirement_with_only_expected_failures() {
        let mut tags = tags();
        tags[2].shows_it_works = false;
        assert_problem(
            check(REQUIREMENTS, &plan(ROWS), &tags),
            "MON-02",
            "expected failure",
        );

        tags.push(tag("MON-02", "SIM-DAY"));
        assert!(check(REQUIREMENTS, &plan(ROWS), &tags).is_ok());
    }

    #[test]
    fn refuses_a_test_of_a_requirement_that_does_not_exist() {
        let mut tags = tags();
        tags.push(tag("MON-99", "CT-MON"));
        assert_problem(
            check(REQUIREMENTS, &plan(ROWS), &tags),
            "MON-99",
            "tests/a.rs",
        );
    }

    #[test]
    fn refuses_a_test_of_something_that_the_plan_says_has_none() {
        let mut tags = tags();
        tags.push(tag("SYS-01", "CT-MON"));
        assert_problem(
            check(REQUIREMENTS, &plan(ROWS), &tags),
            "SYS-01",
            "tests/a.rs has one",
        );
    }

    #[test]
    fn refuses_a_row_that_names_nothing() {
        let rows = ROWS.replace("HT-01, HT-02", "-");
        assert_problem(
            check(REQUIREMENTS, &plan(&rows), &tags()),
            "SYS-01",
            "names nothing",
        );
    }

    #[test]
    fn refuses_a_row_with_an_empty_on_target_cell() {
        let rows = ROWS.replace("HT-01, HT-02 |", "|");
        assert_problem(
            check(REQUIREMENTS, &plan(&rows), &tags()),
            "SYS-01",
            "names nothing",
        );
    }

    #[test]
    fn refuses_repeated_rows() {
        let rows = format!("{ROWS}| MON-02 | CT-MON | - |\n");
        assert_problem(
            check(REQUIREMENTS, &plan(&rows), &tags()),
            "MON-02",
            "more than one row",
        );
        let requirements = format!("{REQUIREMENTS}| MON-02 | Again | Partial | |\n");
        assert_problem(
            check(&requirements, &plan(ROWS), &tags()),
            "MON-02",
            "more than one row",
        );
    }

    #[test]
    fn refuses_an_unknown_status() {
        let requirements = REQUIREMENTS.replace("| Partial |", "| Partly |");
        assert_problem(
            check(&requirements, &plan(ROWS), &tags()),
            "MON-02",
            "no known status",
        );
    }

    #[test]
    fn refuses_documents_that_it_cannot_read() {
        assert!(check("", &plan(ROWS), &tags()).is_err());
        assert!(check(REQUIREMENTS, "", &tags()).is_err());
    }

    /// The IDs in a source file, and whether each test shows that the requirement works.
    fn found(source: &str) -> Vec<(String, bool)> {
        let tags = rust_tags("a.rs", source).unwrap();
        tags.into_iter()
            .map(|tag| (tag.id, tag.shows_it_works))
            .collect()
    }

    #[test]
    fn reads_ids_on_tests() {
        let source = "#[test]\n#[req(\"MON-01\", \"MON-02\")]\nfn a() {}\n\n\
            proptest! {\n    /// Text\n    #[test]\n    #[req(\n        \"MON-03\",\n        \"MON-04\"\n    )]\n    fn b() {}\n}\n\
            #[test]\nfn c() {}\n";
        let ids = ["MON-01", "MON-02", "MON-03", "MON-04"];
        assert_eq!(found(source), ids.map(|id| (id.into(), true)));
    }

    #[test]
    fn marks_ignored_tests_and_expected_failures() {
        let source = "#[test]\n#[req(\"MON-01\")]\n#[should_panic(expected = \"issue #1:\")]\nfn a() {}\n\
            #[test]\n#[should_panic(\n    expected = \"issue #1:\"\n)]\n#[req(\"MON-02\")]\nfn b() {}\n\
            #[test]\n#[ignore]\n#[req(\"MON-03\")]\nfn c() {}\n\
            #[test]\n#[req(\"MON-04\")]\nfn d() {}\n";
        assert_eq!(
            found(source),
            [
                ("MON-01".into(), false),
                ("MON-02".into(), false),
                ("MON-03".into(), false),
                ("MON-04".into(), true)
            ]
        );
    }

    #[test]
    fn marks_tests_that_are_ignored_or_fail_on_a_condition() {
        for attribute in [
            "#[cfg_attr(target_os = \"linux\", ignore)]",
            "#[cfg_attr(target_os = \"linux\", ignore = \"slow\")]",
            "#[cfg_attr(\n    target_os = \"linux\",\n    should_panic(expected = \"issue #1:\")\n)]",
        ] {
            let source = format!("#[test]\n{attribute}\n#[req(\"MON-01\")]\nfn a() {{}}\n");
            assert_eq!(found(&source), [("MON-01".into(), false)], "{attribute}");
        }
        let other = "#[test]\n#[cfg_attr(unix, allow(dead_code))]\n#[req(\"MON-01\")]\nfn a() {}\n";
        assert_eq!(found(other), [("MON-01".into(), true)]);
    }

    #[test]
    fn leaves_out_tests_in_block_comments() {
        let test = "#[test]\n#[req(\"MON-01\")]\nfn a() {}\n";
        for source in [
            format!("/*\n{test}*/\n"),
            format!("/* one /* two */\n{test}*/\n"),
            format!("fn b() {{}} /* text\n{test}*/\n"),
        ] {
            assert_eq!(found(&source), [], "{source}");
        }
    }

    #[test]
    fn a_comment_mark_in_text_does_not_start_a_comment() {
        for text in [
            "// tests/*.rs",
            "/// tests/*.rs",
            "const A: &str = \"/*\";",
            "const A: &str = \"\\\"/*\";",
            "const A: &str = r\"\\\"; const B: &str = \"/*\";",
            "const A: &str = r#\"\"/*\"#;",
            "const A: &[u8] = br#\"\"/*\"#;",
            "const A: (char, &str) = ('\"', \"/*\");",
            "const A: (char, &str) = ('\\'', \"/*\");",
            "fn b<'a>(_: &'a str) { c(\"/*\") }",
            "/* text */",
        ] {
            let source = format!("{text}\n#[test]\n#[req(\"MON-01\")]\nfn a() {{}}\n");
            assert_eq!(found(&source), [("MON-01".into(), true)], "{text}");
        }
    }

    #[test]
    fn leaves_out_tests_in_strings() {
        let source = "const A: &str = r#\"\n#[test]\n#[req(\"MON-01\")]\nfn a() {}\n\"#;\n";
        assert_eq!(found(source), []);
    }

    #[test]
    fn leaves_out_web_page_tests_in_block_comments() {
        let source =
            "/* a note */\n/*\ncheck('HOST-03: works', a);\n*/\ncheck('HOST-04: works', a);\n";
        let tags = web_tags("web.test.js", source);
        let ids: Vec<_> = tags.iter().map(|tag| tag.id.as_str()).collect();
        assert_eq!(ids, ["HOST-04"]);
    }

    #[test]
    fn leaves_out_ids_in_comments() {
        assert_eq!(
            found("// #[req(\"MON-01\")]\n#[test]\n/// #[req(\"MON-02\")]\nfn a() {}\n"),
            []
        );
    }

    #[test]
    fn refuses_ids_on_something_that_is_not_a_test() {
        let problem = rust_tags("a.rs", "#[req(\"MON-01\")]\nfn helper() {}\n").unwrap_err();
        assert!(problem.contains("a.rs") && problem.contains("fn helper()"));
    }

    #[test]
    fn reads_the_suite_at_the_top_of_a_file() {
        let test = "\n#[test]\n#[req(\"MON-01\")]\nfn a() {}\n// CT-LED: not this\n";
        for (comment, suite) in [
            (
                "// This program is free software: you can\n\n//! CT-MON: the monitor",
                Some("CT-MON"),
            ),
            ("//! CT-MON, in part: the monitor", Some("CT-MON")),
            ("//! CLI: the tool", Some("CLI")),
            ("//! The monitor: all of it", None),
        ] {
            let tags = rust_tags("a.rs", &format!("{comment}\n{test}")).unwrap();
            assert_eq!(tags[0].suite.as_deref(), suite, "{comment}");
        }
    }

    #[test]
    fn reads_ids_in_the_names_of_web_page_tests() {
        let source = "// WEB: the page\n\ncheck('HOST-03, HOST-04: works', async () => {});\n\
            knownBug(10, 'HOST-05: reports', async () => {});\ncheck('has no ID', async () => {});\n";
        let tags = web_tags("web.test.js", source);
        let found: Vec<_> = tags
            .iter()
            .map(|tag| (tag.id.as_str(), tag.suite.as_deref(), tag.shows_it_works))
            .collect();
        assert_eq!(
            found,
            [
                ("HOST-03", Some("WEB"), true),
                ("HOST-04", Some("WEB"), true),
                ("HOST-05", Some("WEB"), false)
            ]
        );
    }
}
