# Dependency review: object

| | |
|---|---|
| **Name and version** | `object` 0.39, without its default features, with `read_core` and `elf` |
| **Kind** | Host crate. Not compiled into the firmware |
| **Used by** | `smartcoaster-on-target` |
| **Date reviewed** | 2026-12-31 |
| **Result** | Proposed: adopt |
| **Approved by** | *Waiting for the developer* |
| **Decision record** | [DR-0054](../decisions/DR-0054-on-target-test-program.md) |

## Why it is needed

The test program must find where the firmware keeps the copy of its screen and its log. The ELF file has a list of names
and addresses, and this crate reads it. `probe-rs` uses the same version, so this adds no package.

## Findings

| Area | Finding | Source |
|---|---|---|
| **Age: first release, latest release** | First 2016-08-19, latest 0.41.1 on 2026-12-08. 75 versions | [crates.io](https://crates.io/crates/object/versions) |
| **Stability: version 1.0 or later, how often it breaks compatibility** | Not 1.0. Three new 0.x versions from August to December 2026 | [crates.io](https://crates.io/crates/object/versions) |
| **Activity: recent commits, response to issues** | Two releases in the last two months. Response time: not checked | [crates.io](https://crates.io/crates/object/versions) |
| **Reputation: downloads, well-known users** | 836 million downloads, 199 million recent | [crates.io](https://crates.io/crates/object) |
| **Governance: who maintains it, how many people, what happens if one leaves** | Two owners, in the `gimli-rs` project. One of them has written most of it | [Contributors](https://github.com/gimli-rs/object/graphs/contributors) |
| **Testing: tests, CI, fuzzing** | CI. Fuzzing: not checked | [Workflows](https://github.com/gimli-rs/object/tree/master/.github/workflows) |
| **Documentation** | API documentation with examples | [docs.rs](https://docs.rs/object) |
| **Security: RustSec and GitHub advisories, how past ones were handled, security policy** | No advisory found. Security policy: not checked | [RustSec database](https://github.com/rustsec/advisory-db/tree/main/crates), `cargo deny` 0.22.3 on 2026-12-31 |
| **Unsafe code and build scripts** | 24 lines of its source have the word `unsafe`. Its build script only asks for the version of the compiler | Source of 0.39.1 |
| **Dependencies it brings in** | None beyond those of `probe-rs` | Trial lock file, 2026-12-31 |
| **Licence: compatible with GPL-3.0?** | MIT or Apache-2.0. Compatible | [crates.io](https://crates.io/crates/object) |
| **Firmware only: `no_std`, flash and RAM cost** | Not applicable | - |

## Alternatives considered

| Alternative | Why it was not chosen |
|---|---|
| Read the ELF file ourselves | About 30 lines, but a second copy of code that is built anyway |
| Fixed addresses | They change with every build |

## Risks and conclusion

It reads only files that we built. **Recommendation:** adopt the version that `probe-rs` uses, and update the two
together.
