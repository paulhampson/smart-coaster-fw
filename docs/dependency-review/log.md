# Dependency review: log

| | |
|---|---|
| **Name and version** | `log` 0.4, at 0.4.28 in `Cargo.lock` today |
| **Kind** | Host crate. Not compiled into the firmware |
| **Used by** | `smartcoaster-core`, only when it is built for a computer |
| **Date reviewed** | 2026-12-29 |
| **Result** | Adopt |
| **Approved by** | Paul Hampson, 2026-12-29 |
| **Decision record** | [DR-0006](../decisions/DR-0006-smartcoaster-core-crate.md) |

## Why it is needed

Verification plan change T3 names it. The firmware logs with `defmt`, which needs a debug probe on the other end. On a
computer the same log calls need somewhere to go. The standard library has no logging interface.

It is already used by `firmware-loader-cli` and `smartcoaster-host-core`, but was never reviewed. No new package is added
to `Cargo.lock`.

## Findings

| Area | Finding | Source |
|---|---|---|
| **Age:** first release, latest release | First 2014-12-13, latest 0.4.35 on 2026-10-30. 65 versions | [crates.io](https://crates.io/crates/log/versions) |
| **Stability:** version 1.0 or later, how often it breaks compatibility | Not 1.0. The changelog for 0.4.28 to 0.4.35 marks no breaking change. The minimum Rust version has risen | [Changelog](https://github.com/rust-lang/log/blob/main/CHANGELOG.md) |
| **Activity:** recent commits, response to issues | Last commit 2026-12-29. Six releases from May to October 2026. Response time: not checked | [Commits](https://github.com/rust-lang/log/commits/main) |
| **Reputation:** downloads, well-known users | 1.8 billion downloads, 530 million recent. Already used by other crates in our `Cargo.lock`, such as `env_logger` | [crates.io](https://crates.io/crates/log) |
| **Governance:** who maintains it, how many people, what happens if one leaves | In the `rust-lang` organisation. One person, KodrAus, published most recent versions. Number of maintainers: not found | [Repository](https://github.com/rust-lang/log) |
| **Testing:** tests, CI, fuzzing | Unit and integration tests, and a CI workflow. Its contents were not read. Fuzzing: not found | [Workflows](https://github.com/rust-lang/log/tree/main/.github/workflows) |
| **Documentation** | Full API documentation: not checked for this review | [docs.rs](https://docs.rs/log) |
| **Security:** RustSec and GitHub advisories, how past ones were handled, security policy | No entry in the RustSec database on 2026-12-29. GitHub advisories: not checked. Reports go to the Rust Security Response group | [Security policy](https://github.com/rust-lang/log/security/policy) |
| **Unsafe code** and build scripts | 8 lines of `src/lib.rs` mention `unsafe`. No build script | Source of 0.4.28 |
| **Dependencies it brings in** | None with default features | `Cargo.toml` of 0.4.28 |
| **Licence:** compatible with GPL-3.0? | MIT or Apache-2.0. Compatible | [crates.io](https://crates.io/crates/log) |
| **Firmware only:** `no_std`, flash and RAM cost | Supports `no_std`, but is not built for the coaster, so it costs nothing there | - |

## Alternatives considered

| Alternative | Why it was not chosen |
|---|---|
| Write it ourselves | `println!` would work, but gives no levels and cannot be turned off for one module |
| Use `defmt` on the computer too | It does not link without a target-side logger |
| Drop log messages on a computer | Failing tests and the planned simulated coaster would be harder to understand |
| `tracing` | Larger, and brings in more crates. We need only plain messages |

## Risks and conclusion

The risk is low. All uses go through one file, `logging.rs`, so replacing it means changing that file only.
**Recommendation:** adopt, with default features, at the version already in `Cargo.lock`.
