# Dependency review: defmt-decoder

| | |
|---|---|
| **Name and version** | `defmt-decoder` 1.0.0, fixed to that version |
| **Kind** | Host crate. Not compiled into the firmware |
| **Used by** | `smartcoaster-on-target` |
| **Date reviewed** | 2026-12-31 |
| **Result** | Proposed: adopt |
| **Approved by** | *Waiting for the developer* |
| **Decision record** | [DR-0054](../decisions/DR-0054-on-target-test-program.md) |

## Why it is needed

The firmware sends its log in the compact `defmt` format, with the texts left in the ELF file. This crate turns it back
into text and levels. It comes from the same project as the `defmt` crate in our firmware.

## Findings

| Area | Finding | Source |
|---|---|---|
| **Age: first release, latest release** | First 2020-11-11, latest 1.2.0 on 2026-10-15. 25 versions, two withdrawn. 1.0.0 is from 2025-04-01 | [crates.io](https://crates.io/crates/defmt-decoder/versions) |
| **Stability: version 1.0 or later, how often it breaks compatibility** | Past 1.0. Two minor versions since 1.0.0. How often it breaks compatibility: not checked. We fix the version | [crates.io](https://crates.io/crates/defmt-decoder) |
| **Activity: recent commits, response to issues** | Last push on 2026-12-14. 122 open issues and pull requests. Response time: not checked | [GitHub](https://github.com/knurling-rs/defmt) |
| **Reputation: downloads, well-known users** | 925,000 downloads, 288,000 recent | [crates.io](https://crates.io/crates/defmt-decoder) |
| **Governance: who maintains it, how many people, what happens if one leaves** | The Knurling project: two named owners, a project account and a team | [crates.io](https://crates.io/crates/defmt-decoder) |
| **Testing: tests, CI, fuzzing** | CI, with a check for breaking changes. Fuzzing: not found | [Workflows](https://github.com/knurling-rs/defmt/tree/main/.github/workflows) |
| **Documentation** | A book for `defmt`, and API documentation | [defmt book](https://defmt.ferrous-systems.com/) |
| **Security: RustSec and GitHub advisories, how past ones were handled, security policy** | No advisory found. No `SECURITY.md` at the top of the repository | [RustSec database](https://github.com/rustsec/advisory-db/tree/main/crates), GitHub, `cargo deny` 0.22.3 on 2026-12-31 |
| **Unsafe code and build scripts** | None | Source of 1.0.0 |
| **Dependencies it brings in** | Counted in the review of [probe-rs](probe-rs.md) | Trial lock file, 2026-12-31 |
| **Licence: compatible with GPL-3.0?** | MIT or Apache-2.0. Compatible | [crates.io](https://crates.io/crates/defmt-decoder) |
| **Firmware only: `no_std`, flash and RAM cost** | Not applicable | - |

## Alternatives considered

| Alternative | Why it was not chosen |
|---|---|
| Write it ourselves | The format is not simple, and must match the firmware's `defmt` exactly |
| `defmt-decoder` 1.2.0, which the trial on a coaster used | It needs `defmt-parser` 1.1.0, and Cargo then also moves the firmware from `defmt` 1.0.1 to 1.2.0. A test tool should not change the released firmware |
| `defmt-print`, the program | A second program between the probe and the tests, and its text would have to be read again |

## Risks and conclusion

It must be updated together with `defmt` in the firmware. If the two do not fit, it refuses the ELF file, so the tests
fail and do not pass wrongly. The trial on a coaster used 1.2.0. With 1.0.0, only the build has been tried so far. The
run on a coaster in DR-0054 will use 1.0.0. **Recommendation:** adopt 1.0.0.
