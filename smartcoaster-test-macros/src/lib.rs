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

//! Attributes for tests.

use proc_macro::TokenStream;

/// Names the requirements that a test checks. The IDs are those in `docs/REQUIREMENTS.md`.
///
/// The test itself is left unchanged. The IDs are there to be read from the source.
///
/// ```
/// use smartcoaster_test_macros::req;
///
/// #[req("BOOT-04", "BOOT-07")]
/// fn checks_two_requirements() {}
///
/// checks_two_requirements();
/// ```
///
/// Something that is not written like an ID does not compile:
///
/// ```compile_fail
/// #[smartcoaster_test_macros::req("BOOT4")]
/// fn mistyped() {}
/// ```
#[proc_macro_attribute]
pub fn req(ids: TokenStream, item: TokenStream) -> TokenStream {
    match check_ids(&ids.to_string()) {
        Ok(()) => item,
        Err(message) => format!("compile_error!({message:?});")
            .parse()
            .expect("the generated code is valid"),
    }
}

/// Checks a comma-separated list of quoted requirement IDs, such as `"BOOT-04", "BOOT-07"`.
fn check_ids(ids: &str) -> Result<(), String> {
    // One comma is allowed at the end, as in any Rust list
    let ids = ids.trim();
    let ids = ids.strip_suffix(',').unwrap_or(ids);

    for id in ids.split(',').map(str::trim) {
        let text = id.strip_prefix('"').and_then(|id| id.strip_suffix('"'));
        if !text.is_some_and(is_requirement_id) {
            return Err(format!(
                "expected a requirement ID such as \"HOST-04\", found `{id}`"
            ));
        }
    }
    Ok(())
}

/// True for capital letters, a hyphen and two digits.
fn is_requirement_id(text: &str) -> bool {
    text.split_once('-').is_some_and(|(area, number)| {
        !area.is_empty()
            && area.bytes().all(|b| b.is_ascii_uppercase())
            && number.len() == 2
            && number.bytes().all(|b| b.is_ascii_digit())
    })
}

#[cfg(test)]
mod tests {
    use super::check_ids;

    #[test]
    fn accepts_one_or_more_ids() {
        for ids in [
            r#""HOST-04""#,
            r#""BOOT-04", "BOOT-07""#,
            r#""BOOT-04" , "BOOT-07""#,
            r#""BOOT-04","NVM-11","#,
        ] {
            assert_eq!(check_ids(ids), Ok(()), "{ids}");
        }
    }

    #[test]
    fn refuses_a_missing_id() {
        for ids in ["", " ", ",", r#""HOST-04",,"BOOT-07""#, r#""""#] {
            assert!(check_ids(ids).is_err(), "{ids}");
        }
    }

    #[test]
    fn refuses_an_id_without_quotes() {
        for ids in ["HOST-04", "HOST - 04", r#""HOST-04", BOOT"#, "\"", "4"] {
            assert!(check_ids(ids).is_err(), "{ids}");
        }
    }

    #[test]
    fn refuses_text_that_is_not_an_id() {
        for ids in [
            r#""HOST04""#,
            r#""HOST-4""#,
            r#""HOST-004""#,
            r#""host-04""#,
            r#""HOST-0x""#,
            r#""-04""#,
            r#""HOST-04 ""#,
            r#""HOST-04-05""#,
            r#""HOST-04" "BOOT-07""#,
            r#""HOST-04", "MON""#,
        ] {
            assert!(check_ids(ids).is_err(), "{ids}");
        }
    }

    #[test]
    fn names_the_text_it_refuses() {
        let message = check_ids(r#""HOST-04", "MON""#).unwrap_err();
        assert!(message.contains(r#""MON""#), "{message}");
    }
}
