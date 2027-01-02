# Dependency review: embassy-time-queue-utils

| | |
|---|---|
| **Name and version** | `embassy-time-queue-utils` 0.3.2. We use 0.3.0 today |
| **Kind** | Firmware crate, and development dependency |
| **Used by** | `embassy-rp` and `embassy-time`, in both firmware images. New: named directly by the tests in `smartcoaster-timer-tests` |
| **Date reviewed** | 2027-01-02 |
| **Result** | Adopt |
| **Approved by** | Paul Hampson, 2027-01-02 |
| **Decision record** | [DR-0076](../decisions/DR-0076-correct-the-timer-queue.md) |

## Why it is needed

It keeps the list of timers that tasks wait for. The timer driver in `embassy-rp` cannot work without it. Version 0.3.0
loses a task that asks for a timer that never ends, just after its last timer ended. That is the cause of
[#153](https://github.com/paulhampson/smart-coaster-fw/issues/153). Version 0.3.2 corrects it.

## Findings

| Area | Finding | Source |
|---|---|---|
| **Age:** first release, latest release | First 2025-01-02, latest 0.3.2 on 2026-04-21. 5 versions. 0.3.1 was withdrawn, for a reason that was not found | [crates.io](https://crates.io/crates/embassy-time-queue-utils/versions) |
| **Stability:** version 1.0 or later, how often it breaks compatibility | Not 1.0. 0.3.2 is compatible with 0.3.0, so `embassy-rp` 0.8.0 and `embassy-time` 0.5.0 accept it | [Changelog](https://github.com/embassy-rs/embassy/blob/main/embassy-time-queue-utils/CHANGELOG.md) |
| **Activity:** recent commits, response to issues | Two releases in April 2026. Response time: not checked | [Changelog](https://github.com/embassy-rs/embassy/blob/main/embassy-time-queue-utils/CHANGELOG.md) |
| **Reputation:** downloads, well-known users | 3.97 million downloads, 1.70 million recent, 1.84 million of 0.3.2. Part of the Embassy project | [crates.io](https://crates.io/crates/embassy-time-queue-utils) |
| **Governance:** who maintains it, how many people, what happens if one leaves | The Embassy project, as for [embassy-usb](embassy-usb.md) | [Repository](https://github.com/embassy-rs/embassy) |
| **Testing:** tests, CI, fuzzing | The crate has no tests of its own in the project's test script. The queue that works without the executor is used there by the tests of `embassy-time`. A test for this correction: not found. Our new test covers it | [Test script](https://github.com/embassy-rs/embassy/blob/main/.github/ci/test.sh) |
| **Documentation** | README, changelog and API documentation | [docs.embassy.dev](https://docs.embassy.dev/embassy-time-queue-utils) |
| **Security:** RustSec and GitHub advisories, how past ones were handled, security policy | No entry in the RustSec database on 2027-01-02. No `SECURITY.md` at the top of the repository. GitHub advisories: could not be checked | [RustSec database](https://github.com/rustsec/advisory-db/tree/main/crates) |
| **Unsafe code** and build scripts | A few uses, to keep the queue inside the tasks of the executor. 0.3.2 adds none. The build script does nothing | Source of 0.3.0 and 0.3.2, compared |
| **Dependencies it brings in** | `embassy-executor-timer-queue`, as before, and `heapless` 0.9 in place of 0.8. 0.9.2 is in `Cargo.lock` already, and the queue in our firmware does not use `heapless` | [crates.io index](https://index.crates.io/em/ba/embassy-time-queue-utils) |
| **Licence:** compatible with GPL-3.0? | MIT or Apache-2.0. Compatible | `Cargo.toml` of 0.3.2 |
| **Firmware only:** `no_std`, flash and RAM cost | `no_std`. The sizes are in DR-0076 | Release builds, 2027-01-02 |

**What changed since 0.3.0, in the queue that we use:** a task that is taken out of the queue is no longer marked as queued.
One function was split in two, for other executors. The rest is features that we do not use, and comments.

## Alternatives considered

| Alternative | Why it was not chosen |
|---|---|
| Write it ourselves | `embassy-rp` uses this crate directly, so we would also have to replace its timer driver |
| Stay on 0.3.0, and avoid timers that never end | The fault would stay, and nothing would warn about the next such timer |
| The queue for any executor, in the same crate | It does not have the fault, but holds a fixed number of timers and is slower |

## Risks and conclusion

Every timer in the firmware depends on it, so a new fault would be serious. The change is small and was read. The new test
and the on-target suite check it. To go back, change one entry in `Cargo.lock`. **Recommendation:** adopt 0.3.2.
