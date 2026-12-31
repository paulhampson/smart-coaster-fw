# Dependency review: embassy-usb

| | |
|---|---|
| **Name and version** | `embassy-usb` 0.5.1, the version in `Cargo.lock` today |
| **Kind** | Firmware crate |
| **Used by** | `smartcoaster-application`, only with the `test-cli` feature. The bootloader uses it already |
| **Date reviewed** | 2026-12-30 |
| **Result** | Adopt |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Decision record** | [DR-0025](../decisions/DR-0025-usb-test-image.md) |

## Why it is needed

The test image must appear as a USB serial port. The RP2040 has a USB controller, but the USB protocol above it is
software. This crate has that protocol and the serial port class.

The bootloader has used the same version since before dependencies were reviewed. This change adds an optional entry to the
application. No new package is added to `Cargo.lock`, and the released application does not contain the crate.

## Findings

| Area | Finding | Source |
|---|---|---|
| **Age:** first release, latest release | First 2021-04-21, latest 0.7.0 on 2026-12-07. 9 versions, none withdrawn. We use 0.5.1, of 2025-08-27 | [crates.io](https://crates.io/crates/embassy-usb/versions) |
| **Stability:** version 1.0 or later, how often it breaks compatibility | Not 1.0. 0.7.0 breaks compatibility, and more breaking changes are already listed. The version must fit the USB driver in `embassy-rp`, or the build fails | [Changelog](https://github.com/embassy-rs/embassy/blob/main/embassy-usb/CHANGELOG.md) |
| **Activity:** recent commits, response to issues | Four releases since July 2025, and the changelog lists unreleased changes. Response time: not checked | [Changelog](https://github.com/embassy-rs/embassy/blob/main/embassy-usb/CHANGELOG.md) |
| **Reputation:** downloads, well-known users | 1.56 million downloads, 353,000 recent. Part of the Embassy project | [crates.io](https://crates.io/crates/embassy-usb) |
| **Governance:** who maintains it, how many people, what happens if one leaves | Owned by one person, Dirbaio, and an Embassy team. Two people have published versions | [crates.io](https://crates.io/crates/embassy-usb) |
| **Testing:** tests, CI, fuzzing | The project's test script runs its tests. Fuzzing: not found | [Test script](https://github.com/embassy-rs/embassy/blob/main/.github/ci/test.sh) |
| **Documentation** | README, API documentation and a chapter in the Embassy book | [README](https://github.com/embassy-rs/embassy/blob/main/embassy-usb/README.md) |
| **Security:** RustSec and GitHub advisories, how past ones were handled, security policy | No entry for any Embassy crate in the RustSec database on 2026-12-30. No `SECURITY.md` at the top of the repository. GitHub advisories: could not be checked | [RustSec database](https://github.com/rustsec/advisory-db/tree/main/crates) |
| **Unsafe code** and build scripts | A few uses, nearly all in the Microsoft descriptors, which we do not use. The build script only reads size settings | Source of 0.5.1 |
| **Dependencies it brings in** | Without its default feature: `embassy-futures`, `embassy-net-driver-channel`, `embassy-sync`, `embassy-usb-driver`, `embedded-io-async`, `heapless` and `defmt`. All are in `Cargo.lock` already | `Cargo.toml` of 0.5.1 |
| **Licence:** compatible with GPL-3.0? | MIT or Apache-2.0. Compatible | [crates.io](https://crates.io/crates/embassy-usb) |
| **Firmware only:** `no_std`, flash and RAM cost | `no_std`. Nothing in the release. The whole test interface, with this crate, adds about 82 KB of flash and 7 KB of static RAM to the test image | Trial build, 2026-12-30 |

## Alternatives considered

| Alternative | Why it was not chosen |
|---|---|
| Write it ourselves | USB start-up and the serial class are a lot of code, and hard to get right |
| `usb-device` with `usbd-serial` | A second USB library beside the one in the bootloader. It does not fit the async tasks |
| `embassy-usb` 0.7.0 | It needs a newer USB driver interface than the one in our `embassy-rp`, so all Embassy crates would have to change in both images |

## Risks and conclusion

A fault in it could make the test image fail when the release does not. The release image is tested by itself for that
reason. It must be updated together with `embassy-rp`. **Recommendation:** adopt 0.5.1 with `default-features = false`
and the `defmt` feature, as an optional dependency for `test-cli`. The bootloader's entry does not change.
