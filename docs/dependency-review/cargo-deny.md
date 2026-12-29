# Dependency review: cargo-deny

| | |
|---|---|
| **Name and version** | `cargo-deny` 0.22.3 |
| **Kind** | CI tool |
| **Used by** | The `static` job in `.github/workflows/rust.yml` |
| **Date reviewed** | 2026-12-29 |
| **Result** | Adopt |
| **Approved by** | Paul Hampson, 2026-12-29 |
| **Decision record** | [DR-0005](../decisions/DR-0005-static-checks-in-ci.md) |

## Why it is needed

Verification plan check ST-5 names it. It compares `Cargo.lock` with the RustSec database, and checks the licence and
source of every crate. Cargo cannot do any of these by itself. `cargo audit` checks advisories but not licences.

It runs only in CI. It is not linked into the firmware, the tools or the web page.

## Findings

| Area | Finding | Source |
|---|---|---|
| **Age:** first release, latest release | First 2019-05-13, latest 0.22.3 on 2026-12-03. 123 versions | [crates.io](https://crates.io/crates/cargo-deny/versions) |
| **Stability:** version 1.0 or later, how often it breaks compatibility | Not 1.0. Settings change between 0.x versions, so the version is pinned | [Changelog](https://github.com/EmbarkStudios/cargo-deny/blob/main/CHANGELOG.md) |
| **Activity:** recent commits, response to issues | Last commit 2026-12-08. Five releases in November and December 2026, mostly fixes for reported issues. Response time: not found | [Commits](https://github.com/EmbarkStudios/cargo-deny/commits/main) |
| **Reputation:** downloads, well-known users | 9.6 million downloads, 3.5 million recent. Well-known users: not checked | [crates.io](https://crates.io/crates/cargo-deny) |
| **Governance:** who maintains it, how many people, what happens if one leaves | Owned by Embark Studios. One person wrote 77 of the 2026 commits, and the next most active wrote 1. If they leave, `cargo audit` could replace the advisory check | [Commits](https://github.com/EmbarkStudios/cargo-deny/commits/main) |
| **Testing:** tests, CI, fuzzing | 282 files under `tests/`. CI runs lint and tests on Linux and macOS. Fuzzing: not found | [CI](https://github.com/EmbarkStudios/cargo-deny/blob/main/.github/workflows/ci.yaml) |
| **Documentation** | A full book covering every setting | [Book](https://embarkstudios.github.io/cargo-deny/) |
| **Security:** RustSec and GitHub advisories, how past ones were handled, security policy | No RustSec advisory for `cargo-deny` in the database of 2026-12-29. GitHub advisories: not checked. Has a security policy | [RustSec database](https://github.com/rustsec/advisory-db/tree/main/crates) |
| **Unsafe code** and build scripts | 7 unsafe blocks in its own source. No build script of its own | [Source](https://github.com/EmbarkStudios/cargo-deny/tree/main/src) |
| **Licence:** compatible with GPL-3.0? | MIT or Apache-2.0. Compatible, and it is not distributed with the product | [crates.io](https://crates.io/crates/cargo-deny) |
| **Dependencies it brings in** | Its lock file lists 188 packages, itself included. They were not reviewed one by one. The released program is used, so they are not added to our `Cargo.lock` | [Cargo.lock](https://github.com/EmbarkStudios/cargo-deny/blob/main/Cargo.lock) |
| **Firmware only:** `no_std`, flash and RAM cost | Not applicable | - |

## Alternatives considered

| Alternative | Why it was not chosen |
|---|---|
| `cargo audit` | No licence or source checks, which ST-5 needs |
| `cargo-deny-action` | Runs the same tool, but adds a GitHub Action to trust as well |
| `cargo install cargo-deny` | Builds the tool from source, which makes the job slower |
| Write it ourselves | Much more work, and easy to get wrong |

## Risks and conclusion

- **A changed or malicious download.** CI downloads release 0.22.3 from GitHub and checks it against a SHA-256 stored in
  the workflow. The job has read-only access to the repository.
- **A new advisory can fail CI with no change to the code.** This is intended for vulnerabilities. Other advisories are
  only reported.
- **It needs the network** to fetch the RustSec database.

Removing it would mean deleting one CI step and `deny.toml`. **Recommendation:** adopt version 0.22.3, pinned by version
and SHA-256.
