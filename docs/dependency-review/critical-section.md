# Dependency review: critical-section

| | |
|---|---|
| **Name and version** | `critical-section` 1.2.0 with the `std` feature |
| **Kind** | Development dependency |
| **Used by** | Tests of `smartcoaster-core` |
| **Date reviewed** | 2026-12-29 |
| **Result** | Adopt |
| **Approved by** | Paul Hampson, 2026-12-29 |
| **Decision record** | [DR-0006](../decisions/DR-0006-smartcoaster-core-crate.md) |

## Why it is needed

The message channels and the clock use critical sections. On the coaster `embassy-rp` provides them. On a computer
something else must, or the tests do not link. The `std` feature of this crate does it with a standard mutex.

It is already in the firmware, brought in by the Embassy crates. This change adds a direct entry for tests only. No new
package is added to `Cargo.lock`.

## Findings

| Area | Finding | Source |
|---|---|---|
| **Age:** first release, latest release | First 2021-05-09. Latest usable 1.2.0 on 2024-10-16. 19 versions | [crates.io](https://crates.io/crates/critical-section/versions) |
| **Stability:** version 1.0 or later, how often it breaks compatibility | 1.x since August 2022. **Every version except 1.2.0 has been withdrawn (yanked)**, with no reason recorded. 1.2.0 fixed two soundness faults, and the older ones were withdrawn the same day. 1.3.0 was withdrawn 15 minutes after its release on 2026-06-09, and its main addition was then reverted | [Changelog](https://github.com/rust-embedded/critical-section/blob/main/CHANGELOG.md), [versions](https://crates.io/api/v1/crates/critical-section/versions) |
| **Activity:** recent commits, response to issues | Last commit 2026-06-29. Three open issues. Response time: not checked | [Commits](https://github.com/rust-embedded/critical-section/commits/main) |
| **Reputation:** downloads, well-known users | 170 million downloads, 70 million recent. Used by Embassy | [crates.io](https://crates.io/crates/critical-section) |
| **Governance:** who maintains it, how many people, what happens if one leaves | The HAL team of the Rust Embedded working group. One person, Dirbaio, published every version | [Repository](https://github.com/rust-embedded/critical-section) |
| **Testing:** tests, CI, fuzzing | CI has test, lint and format workflows. Their contents were not read. Fuzzing: not found | [Workflows](https://github.com/rust-embedded/critical-section/tree/main/.github/workflows) |
| **Documentation** | The README explains how to provide an implementation | [README](https://github.com/rust-embedded/critical-section#readme) |
| **Security:** RustSec and GitHub advisories, how past ones were handled, security policy | No entry in the RustSec database on 2026-12-29. GitHub advisories and security policy: not checked | [RustSec database](https://github.com/rustsec/advisory-db/tree/main/crates) |
| **Unsafe code** and build scripts | The whole purpose is a small `unsafe` interface. No build script | Source of 1.2.0 |
| **Dependencies it brings in** | None | `Cargo.toml` of 1.2.0 |
| **Licence:** compatible with GPL-3.0? | MIT or Apache-2.0. Compatible | [crates.io](https://crates.io/crates/critical-section) |
| **Firmware only:** `no_std`, flash and RAM cost | No change. The `std` feature is used only in tests on a computer | - |

## Alternatives considered

| Alternative | Why it was not chosen |
|---|---|
| Write it ourselves | It needs `unsafe` code in our tests, to do what the crate already does |
| The `std` feature of `embassy-time` | It turns this on as well, but also uses the real clock, which clashes with the test clock |
| Test only code without channels or timers | Leaves out the HX711 driver now and every task later |

## Risks and conclusion

If 1.2.0 were withdrawn too, `Cargo.lock` would still select it, and the firmware would have the same problem already.
**Recommendation:** adopt 1.2.0, as a development dependency only.
