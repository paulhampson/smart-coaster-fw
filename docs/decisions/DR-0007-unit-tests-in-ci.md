# DR-0007: Run unit tests in CI and mark known bugs as expected failures

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-29 |
| **Approved by** | Paul Hampson, 2026-12-29 |
| **Requirements** | BOOT-04, BOOT-05, BOOT-07, HOST-01, HOST-04 |
| **Related** | [Dependency review of proptest](../dependency-review/proptest.md), [#10](https://github.com/paulhampson/smart-coaster-fw/issues/10), [#30](https://github.com/paulhampson/smart-coaster-fw/issues/30), [#31](https://github.com/paulhampson/smart-coaster-fw/issues/31), [#32](https://github.com/paulhampson/smart-coaster-fw/issues/32) |

## Context

CI runs no tests of the product. The only tests in `smartcoaster-host-core` and `smartcoaster-shared-utils` are
placeholders, and `smartcoaster-messages` has none. The verification plan starts with unit tests for these three crates
(UT-MSG, UT-HOST and UT-UTIL), because they already build on a computer.

Correct tests will fail today, because the code has bugs. The plan (section 8.3) says such tests are marked as expected
failures with an issue number, but not how. The plan also says each test carries the IDs of the requirements it checks,
with a macro that does not exist yet.

A trial of the tests found these bugs. The last three were new, and were given issues while this record was being reviewed:

| Bug | Seen in the trial |
|---|---|
| A rejected image counts as success ([#10](https://github.com/paulhampson/smart-coaster-fw/issues/10)) | `Goodbye(DownloadHashMismatch)` ends the session exactly like a success |
| The host session panics on an unexpected chunk size ([#30](https://github.com/paulhampson/smart-coaster-fw/issues/30)) | A size of 0 divides by zero, and a size over 256 reads past the end of a buffer. Both also happen in release builds. Released bootloaders always ask for 256, so this needs a faulty or different device. An empty firmware file also panics, in debug builds only |
| The number of chunks shown is one too low when the image is one byte longer than a whole number of chunks ([#31](https://github.com/paulhampson/smart-coaster-fw/issues/31)) | A 257-byte image gives 1 instead of 2, and a 1-byte image gives 0 |
| Text wrapping ([#32](https://github.com/paulhampson/smart-coaster-fw/issues/32)) | The hyphen of a split word goes past the edge. The word after a split word is joined to it. Each line keeps a space at its end, so centred text is 3 pixels too far left, and a line of 21 characters loses its first pixels. Text over 100 characters, or a long word with accented letters, panics. No message in the firmware today is known to be cut off or to panic |

## Decision

Add the three groups of tests, a CI job that runs them, and the two kinds of mark. Change no product code.

1. **Tests.** Each crate gets a `tests/` directory that uses only its public functions. The placeholders are removed.

   | Group | Checks |
   |---|---|
   | UT-MSG | Every message: exact bytes on the wire, so that a change that breaks released bootloaders is noticed; round trip; largest size fits the device's 1024-byte buffer. CRC against a published value, and with every kind of single-bit damage. Split, joined, short and damaged frames. Random bytes never panic |
   | UT-HOST | Every state with the expected message, each unexpected one, damaged data, and data that arrives in pieces or joined. Chunk contents, last-chunk padding, repeated and out-of-range chunks. Hash against a published value. Progress. Rejected image. Random bytes never panic |
   | UT-UTIL | Wrapping at, below and above the line length; no visible line is too wide; no word is lost. Text drawn into a fake 128 x 64 display is centred, left and right aligned, and inside the display |

2. **Expected failures** use Rust's own `#[should_panic(expected = "issue #10:")]`. The check that fails because of the bug
   has `issue #10:` in its message. A trial showed that the run fails if the bug is fixed, or if the test fails
   anywhere else. The `clippy` lint `should_panic_without_expect` is turned on in the three crates, so a mark without a
   message fails CI.
3. **Requirement tags.** A new crate, `smartcoaster-test-macros`, holds the attribute `#[req("HOST-04")]`. It takes one or
   more IDs, gives a compile error if one is not written like an ID, and leaves the test unchanged. It has no
   dependencies and is used only by tests. ST-6, which will collect the tags, is not part of this change.
4. **Property tests** use `proptest` 1.12.0, as the plan says. CI sets a fixed seed.
5. **CI.** A new job, `unit and component`, runs `cargo test` for the four crates on every pull request, push to `main` and
   tag. The `release` job waits for it.
6. **New bugs** get an issue each, if the developer agrees, and their tests are marked with its number. A bug without an
   agreed issue gets no test in this change, and the report says so.

```mermaid
flowchart LR
    t["Test of correct behaviour"] --> q{"Open bug?"}
    q -- no --> n["Normal test"]
    q -- yes --> m["Marked with its issue number"]
    m -- "fails at the marked check" --> ok["CI passes"]
    m -- "passes, or fails elsewhere" --> bad["CI fails:<br/>remove the mark or fix the test"]
```

[#26](https://github.com/paulhampson/smart-coaster-fw/issues/26) (version always 0.0.0) gets no expected failure, because it
is not decided which version the host should send. UT-MSG does check that real version numbers survive the round trip.

## Why this option

- The first real tests arrive without touching the firmware, so nothing needs checking on a coaster.
- The expected-failure mark needs no new code, and works with property tests too.
- Exact wire bytes protect coasters in use, which keep their old bootloader.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | No product tests, and later stages of the plan have nothing to build on |
| `#[ignore]` for known bugs | Simple | The test does not run, so nobody notices when the bug is fixed. `AGENTS.md` forbids it |
| Our own `#[known_bug(10)]` macro | The number is written once, and marks are easy to list | More code to maintain for what the language already does. Searching for `issue #` lists the marks |
| Fix the bugs in the same change | No marks needed | A second purpose. Some fixes change what users see and need their own decision |
| Requirement IDs in comments | No new crate | A mistyped tag goes unnoticed, and every test would be edited again for ST-6 |
| Use `cargo nextest` now | Matches the plan's rule for application tests | Another tool to review. These tests share no state, so it gives nothing yet |
| Random seed in CI | Finds more over time | A pull request could fail for a fault it did not cause |

## Consequences

- A pull request that breaks messages, the host session or text wrapping fails CI.
- Whoever fixes a marked bug must also remove its mark.
- `Cargo.lock` gains the crates that `proptest` needs, and newer `bitflags` and `libc`.
- No change to stored data, the update protocol or what users see.

## Benefits

- Real tests in CI, and a way to merge tests for bugs that are still open.
- The four bugs above are pinned down by tests.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The `Cargo.lock` change alters the application | Unlikely. The firmware uses the changed crates only in a build script | Compare the firmware before and after, and report the result |
| A fix for #10 uses a different interface from the one the test expects (an error from the session) | Possible, minor | The fix updates the test, with approval |
| Exact wire bytes make an intended protocol change more work | Certain, minor | This is the purpose: the change must be deliberate |
| A fixed seed misses a rare case | Possible, minor | Runs on a developer's computer use new seeds |

## Verification

- The tests are the change. Each normal test will be seen to fail once, by breaking the code it checks for a moment.
- Each marked test will be seen to fail at its marked check. For #10, a trial fix will show that CI then fails until the
  mark is removed.
- The tag macro has its own tests, written first.
- Both firmware images, the command-line tool and the web page module are built, and all static checks run.
- Not tested: nothing is run on a coaster.

## Changes to grounding documents

The exact changes to the verification plan, requirements, architecture and `AGENTS.md`. No requirement or status changes.
Applied after approval.

```diff
diff --git a/AGENTS.md b/AGENTS.md
index b814ecb..13dfb8c 100644
--- a/AGENTS.md
+++ b/AGENTS.md
@@ -126,3 +126,3 @@ Dependencies already in use when this rule was added have not been reviewed.
 |---|---|
-| Test a crate that runs on a computer | `cargo test -p smartcoaster-messages` (also `smartcoaster-host-core`, `smartcoaster-shared-utils`) |
+| Test a crate that runs on a computer | `cargo test -p smartcoaster-messages` (also `smartcoaster-host-core`, `smartcoaster-shared-utils`, `smartcoaster-test-macros`) |
 | Build the firmware | `cargo xtask build application` and `cargo xtask build bootloader` |
diff --git a/docs/ARCHITECTURE.md b/docs/ARCHITECTURE.md
index 4ea2a33..4256482 100644
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ -128,2 +128,3 @@ flowchart TD
     xtask["xtask<br/>build and flash commands"]
+    tm["smartcoaster-test-macros<br/>requirement tags on tests"]
 
@@ -956,2 +957,3 @@ flowchart TD
         st["static<br/>format, lint, dependencies"]
+        ut["unit and component<br/>unit tests"]
         fw["build<br/>bootloader, application, size check"]
@@ -962,2 +964,3 @@ flowchart TD
     st -- "v tag only" --> rel["release<br/>draft GitHub release"]
+    ut -- "v tag only" --> rel
     fw -- "v tag only" --> rel
@@ -987,4 +990,4 @@ The application records its version, git commit and tag at build time with the `
   module.
-- **Testing:** there are no real automated tests yet. [VERIFICATION_PLAN.md](VERIFICATION_PLAN.md) describes the
-  planned CI and on-target tests.
+- **Testing:** CI runs unit tests for the messages, the host session and the shared drawing helpers. The application and
+  bootloader have no automated tests yet. [VERIFICATION_PLAN.md](VERIFICATION_PLAN.md) describes the full plan.
 
diff --git a/docs/REQUIREMENTS.md b/docs/REQUIREMENTS.md
index 23b1352..e1c93bb 100644
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
@@ -184,3 +184,3 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 | SYS-07 | The menu library shall provide a builder that handles menus starting with a section heading. | Planned | `simple-embedded-graphics-menu/TODO.md`. A workaround is in place. |
-| SYS-08 | Consumption calculations shall have automated tests, run in CI. | Planned | Review. The only two tests in the repository are placeholders. |
+| SYS-08 | Consumption calculations shall have automated tests, run in CI. | Planned | Review. CI runs unit tests, but none cover these calculations yet. |
 | SYS-09 | A test build shall provide a command interface over USB serial to operate the inputs, inject weights and faults, and read the device state. | Planned | [Verification plan](VERIFICATION_PLAN.md), section 4 |
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
index e102f06..e997263 100644
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -68,4 +68,4 @@ Three decisions shape the plan:
 - CI builds the bootloader, application, command-line tool and web page, and runs the L0 static checks except ST-4 and
-  ST-6. It runs no product tests.
-- The only two tests in the repository are placeholders.
+  ST-6. The `unit and component` job runs UT-MSG, UT-HOST and UT-UTIL.
+- No firmware application code has tests yet.
 - `smartcoaster-messages`, `smartcoaster-host-core` and `smartcoaster-shared-utils` already build and run tests on a
@@ -103,3 +103,4 @@ settings can be faked without further change.
 - **One process per test:** the application's channels and stores are `static`. Run tests with `cargo nextest`, which
-  starts a process for each test, so no state leaks between them.
+  starts a process for each test, so no state leaks between them. The first unit tests do not use that code, so they run
+  with `cargo test`. `cargo nextest` is added with the first tests that need it.
 - **Flash model:** a RAM-backed `NorFlash` with the real page and sector sizes. It rejects writes to flash that has not
@@ -136,4 +137,5 @@ For reference, release v2026.1.0 uses about 209 KB of flash and 32 KB of static
 
-UT-CALC and UT-MSG also use property tests (`proptest`), such as "the total never decreases within a day" and "decoding
-an encoded message gives the original".
+UT-CALC, UT-MSG, UT-HOST and UT-UTIL also use property tests (`proptest`), such as "the total never decreases within a
+day" and "decoding an encoded message gives the original". CI uses a fixed seed, so that a pull request cannot fail on a
+random case that has nothing to do with it. Runs on a developer's computer use a new seed each time.
 
@@ -513,2 +515,5 @@ person chooses the tag to test. The `publish` workflow only reads the report as
   number.
+- Off device, the mark is `#[should_panic(expected = "issue #10:")]`, and only the check that fails because of the bug has
+  `issue #10:` in its message. A failure anywhere else in the test is still a failure. `clippy` refuses `#[should_panic]`
+  without an expected message.
 - If such a test starts to pass, the run fails until the mark is removed. Fixed bugs therefore gain a permanent test.
@@ -518,5 +523,6 @@ person chooses the tag to test. The `publish` workflow only reads the report as
 
-Tests carry the IDs of the requirements they check, for example `#[req("MON-05")]`. A small attribute macro
-records them, and the on-target program also lists them with `--list`. ST-6 collects these and compares them with
-REQUIREMENTS.md.
+Tests carry the IDs of the requirements they check, for example `#[req("MON-05")]`. A small attribute macro in
+`smartcoaster-test-macros` checks the form of the ID and leaves the test unchanged. The on-target program also lists the
+IDs with `--list`. ST-6 collects them from the source and compares them with REQUIREMENTS.md. A test of a shared helper
+that no requirement describes, such as UT-UTIL, has no ID.
 
@@ -623,4 +629,4 @@ the pull request that builds it.
 | BOOT-03 | XFR | RT-04, RT-09 |
-| BOOT-04 | UT-MSG, XFR | RT-04 |
-| BOOT-05 | XFR | RT-05 |
+| BOOT-04 | UT-MSG, UT-HOST, XFR | RT-04 |
+| BOOT-05 | UT-HOST, XFR | RT-05 |
 | BOOT-06 | - | RT-08 |
@@ -632,3 +638,3 @@ the pull request that builds it.
 |---|---|---|
-| HOST-01 | CLI, ST-2 | RT-04 |
+| HOST-01 | UT-HOST, CLI, ST-2 | RT-04 |
 | HOST-02 | CLI | RT-04 |
```
