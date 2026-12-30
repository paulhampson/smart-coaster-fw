# Dependency review: embassy-boot

| | |
|---|---|
| **Name and version** | `embassy-boot` 0.6.1, the version in `Cargo.lock` today |
| **Kind** | Firmware crate |
| **Used by** | `smartcoaster-bootloader-core`, in the bootloader and in its tests on a computer |
| **Date reviewed** | 2026-12-30 |
| **Result** | Adopt |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Decision record** | [DR-0011](../decisions/DR-0011-testable-download-loop.md) |

## Why it is needed

The download loop writes new firmware and marks it for installation with this crate's `BlockingFirmwareUpdater`. Today
the bootloader gets that type through `embassy-boot-rp`, which builds only for the RP2040. `embassy-boot` is the part of it
with no hardware code, and builds on a computer too.

It is already in both firmware images, brought in by `embassy-boot-rp`. This change adds a direct entry. No new package is
added to `Cargo.lock`, and the coaster runs the same code as before.

## Findings

| Area | Finding | Source |
|---|---|---|
| **Age:** first release, latest release | First 2022-02-09, latest 0.7.0 on 2026-03-20. 10 versions, none withdrawn. We use 0.6.1, of 2025-08-27 | [crates.io](https://crates.io/crates/embassy-boot/versions) |
| **Stability:** version 1.0 or later, how often it breaks compatibility | Not 1.0. The version must match the one that `embassy-boot-rp` uses, or the build fails | [Changelog](https://github.com/embassy-rs/embassy/blob/main/embassy-boot/CHANGELOG.md) |
| **Activity:** recent commits, response to issues | Four releases since July 2025, and the changelog lists unreleased changes. Response time: not checked | [Changelog](https://github.com/embassy-rs/embassy/blob/main/embassy-boot/CHANGELOG.md) |
| **Reputation:** downloads, well-known users | 442,000 downloads, 306,000 recent. Part of the Embassy project | [crates.io](https://crates.io/crates/embassy-boot) |
| **Governance:** who maintains it, how many people, what happens if one leaves | Owned by one person, lulf, and an Embassy team. Two people have published versions | [crates.io](https://crates.io/crates/embassy-boot) |
| **Testing:** tests, CI, fuzzing | Unit tests, including swap and revert, which the project's test script runs. Fuzzing: not found | [Test script](https://github.com/embassy-rs/embassy/blob/main/.github/ci/test.sh) |
| **Documentation** | README, API documentation and a chapter in the Embassy book | [README](https://github.com/embassy-rs/embassy/blob/main/embassy-boot/README.md) |
| **Security:** RustSec and GitHub advisories, how past ones were handled, security policy | No entry for any Embassy crate in the RustSec database on 2026-12-30. GitHub advisories and security policy: not checked | [RustSec database](https://github.com/rustsec/advisory-db/tree/main/crates) |
| **Unsafe code** and build scripts | `unsafe` only where it reads partition addresses from the linker script. The new crate does not call those functions. No build script | Source of 0.6.1 |
| **Dependencies it brings in** | `digest`, `embassy-embedded-hal`, `embassy-sync`, `embedded-storage`, `embedded-storage-async` and `signature`. All are in the firmware already | `Cargo.toml` of 0.6.1 |
| **Licence:** compatible with GPL-3.0? | MIT or Apache-2.0. Compatible | [crates.io](https://crates.io/crates/embassy-boot) |
| **Firmware only:** `no_std`, flash and RAM cost | `no_std`. No cost, because it is in the bootloader already | Source of 0.6.1 |

## Alternatives considered

| Alternative | Why it was not chosen |
|---|---|
| Write it ourselves | It is proven code that every update depends on |
| Our own trait for "write, accept, reject", implemented in the bootloader crate | Adds code to the bootloader. The tests would use a stand-in for the updater, and could not show which firmware starts afterwards |
| `embassy-boot-rp` | Does not build for a computer |

## Risks and conclusion

`embassy-boot` and `embassy-boot-rp` must be updated together. If they are not, the bootloader does not compile, so it
cannot go unnoticed. **Recommendation:** adopt 0.6.1, with default features.
