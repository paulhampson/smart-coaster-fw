# Dependency review: probe-rs

| | |
|---|---|
| **Name and version** | `probe-rs` 0.32.0, without its default features, with `builtin-targets`, `builtin-formats` and `cmsisdap_v1` |
| **Kind** | Host crate. Not compiled into the firmware |
| **Used by** | `smartcoaster-on-target` |
| **Date reviewed** | 2026-12-31 |
| **Result** | Proposed: adopt |
| **Approved by** | *Waiting for the developer* |
| **Decision record** | [DR-0054](../decisions/DR-0054-on-target-test-program.md) |

## Why it is needed

The on-target tests flash and reset the coaster, and read its log and screen, over one connection to the debug probe.
[DR-0001](../decisions/DR-0001-on-target-tests-in-rust.md) chose this library for that. Nothing in the repository can do
it. The `probe-rs` program, which developers use already, is built on it.

## Findings

| Area | Finding | Source |
|---|---|---|
| **Age: first release, latest release** | First 2019-10-23, latest 0.32.0 on 2026-07-22. 41 versions, one withdrawn (0.5.2) | [crates.io](https://crates.io/crates/probe-rs/versions) |
| **Stability: version 1.0 or later, how often it breaks compatibility** | Not 1.0. Two or three versions a year since 2025, and each 0.x may break compatibility | [crates.io](https://crates.io/crates/probe-rs/versions) |
| **Activity: recent commits, response to issues** | Last push on 2026-12-31. 356 open issues and pull requests. Response time: not checked | [GitHub](https://github.com/probe-rs/probe-rs) |
| **Reputation: downloads, well-known users** | 1.14 million downloads, 397,000 recent. About 3,060 stars | [crates.io](https://crates.io/crates/probe-rs) |
| **Governance: who maintains it, how many people, what happens if one leaves** | Two named owners and a team. Four people have more than 500 commits each | [Contributors](https://github.com/probe-rs/probe-rs/graphs/contributors) |
| **Testing: tests, CI, fuzzing** | CI, and a smoke test workflow. Fuzzing: not found | [Workflows](https://github.com/probe-rs/probe-rs/tree/master/.github/workflows) |
| **Documentation** | A website and API documentation | [probe.rs](https://probe.rs/docs/), [docs.rs](https://docs.rs/probe-rs/0.32.0) |
| **Security: RustSec and GitHub advisories, how past ones were handled, security policy** | No advisory found. No `SECURITY.md` at the top of the repository. One of its dependencies, `bincode`, is reported as unmaintained | [RustSec database](https://github.com/rustsec/advisory-db/tree/main/crates), GitHub, `cargo deny` 0.22.3 on 2026-12-31 |
| **Unsafe code and build scripts** | 6 lines of its source have the word `unsafe`. The build script packs its list of chips into one file | Source of 0.32.0 |
| **Dependencies it brings in** | With the other two crates of this change, about 110 packages. It forces `serialport` from 4.8.1 to 4.9 or later, because both need `core-foundation` on macOS. No firmware package changes. No system library is needed on Linux | Trial lock file, 2026-12-31 |
| **Licence: compatible with GPL-3.0?** | MIT or Apache-2.0. Compatible, and so are all the packages it brings in | [crates.io](https://crates.io/crates/probe-rs), `cargo deny` |
| **Firmware only: `no_std`, flash and RAM cost** | Not applicable | - |

## Alternatives considered

| Alternative | Why it was not chosen |
|---|---|
| Write it ourselves | The debug protocol, the probe's USB protocol and flash programming are a very large job |
| Call the `probe-rs` or `openocd` program | Each holds the probe by itself, so a test could not read the log and the screen at the same time |
| `probe-rs` 0.31.0 | Older, with no benefit found. The program on the test computer is 0.32.0 |

## Risks and conclusion

It can write to the coaster's flash and memory, which is its purpose. A fault in it could make a test fail wrongly, or
damage a test coaster. It never reaches a user. In a trial on a coaster, it flashed, reset, and read the log and the
screen without a fault. Only one source file uses it, so that a new version touches little code. **Recommendation:**
adopt 0.32.0.
