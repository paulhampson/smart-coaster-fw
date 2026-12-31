# DR-0054: Build the on-target test program, with the start-up test

| | |
|---|---|
| **Status** | Accepted by the project owner on 2026-12-31, relayed by the coordinator (decision 0049), with two amendments: [a build for ARM Linux](#amendment-a-build-for-arm-linux) and [stricter checks](#amendment-stricter-checks) |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | SYS-01, in part (HT-01). No status changes |
| **Related** | Carries out [DR-0001](DR-0001-on-target-tests-in-rust.md). Uses the test image of [DR-0025](DR-0025-usb-test-image.md). OI-0014 and OI-0018 stay open. Dependency reviews, which need approval too: [probe-rs](../dependency-review/probe-rs.md), [defmt-decoder](../dependency-review/defmt-decoder.md) and [object](../dependency-review/object.md) |

## Context

The test image takes commands over USB, but no program uses it yet. DR-0001 and section 6.1 of the verification plan
describe that program. This change builds it, with its first test, HT-01: the wait screen appears within 5 seconds of a
reset, with no errors in the log.

What limits the choice:

- One program must hold the debug probe for the whole run, and read the log while tests use the probe.
- A lost error message must not look like a pass.
- The released firmware must not change because of a test tool.
- A run must need nobody at the coaster.

A throwaway trial ran on a coaster with PCB revision 1 on 2026-12-31. Power could not be switched, so each start was a
reset by the debug probe.

| Question | Result |
|---|---|
| Flash both images, erase the settings and history, and verify | 30 s |
| Wait screen after a reset, 5 times | 0.94 s each time. Every pixel below the status bar matched the reference image |
| USB port back after a reset, 5 times | 0.81 to 0.93 s |
| Read the log and the screen while the firmware runs | Worked. The longest gap between two reads of the log was 29 ms, and at most 74 bytes of the 1,024 in its buffer were waiting |
| A scale fault, set with `fault scale on` | The error message was in the log |
| A real panic | The message was in the log, and the processor was seen to stop in the fault handler |

## Decision

Add a crate, `smartcoaster-on-target`, and the command `cargo xtask on-target`, which builds what is needed and runs it.

```mermaid
flowchart LR
    tests["Tests<br/>HT-01"] --> c["Coaster"]
    c --> dev{{"Device"}}
    dev --> real["Real coaster"]
    dev --> sim["Simulated coaster,<br/>in CI"]
    real -- "test commands" --> usb["USB"]
    real -- "reset, screen" --> probe["One probe-rs session"]
    thread["Log thread"] -- "every 5 ms" --> probe
    thread --> check["Log check"]
    c --> files["Evidence files"]
    check --> files
```

**1. One interface, two coasters.** Tests use a `Coaster`. Behind it, a small trait, `Device`, has a real and a
simulated version. The simulated one is the coaster of `smartcoaster-sim`, so HT-01 also runs in CI.

**2. The log.** A thread reads the log every 5 ms and decodes it. These fail the test that is running, even if its own
checks pass:

- an error-level message that the test does not expect
- a panic, or a hard fault without a message
- a restart that the test did not ask for
- a log that is damaged or incomplete

While the program is connected, the firmware waits if the log buffer is full, so no message is lost. The bootloader's
log is read too, but nothing is written to it: the application uses the same RAM a moment later, and a write could
damage it.

**3. No old screens.** RAM keeps its contents through a reset. Before each reset the program overwrites the copy of the
screen and the marks of both logs, so a screen from before the reset cannot pass a test.

**4. A known start.** A run flashes the bootloader and test image, and erases the settings and history. It also erases
the bootloader's state sector, so that an update left unfinished by an earlier run has no effect. Each test then starts
with a reset by the probe.

**5. HT-01** passes if the wait screen matches its reference image within 5 s of the reset, with the status bar left out
because it shows the time. `status` over USB must then say `Monitoring` and `WaitingForActivity`. The test watches the
log until 5 s after the reset.

**6. Time limits.** Each test has one. Every wait checks it, so a coaster that hangs fails the test and the run goes on.

**7. Checking the program itself.** `--self-check` makes a real coaster log an error and then panic, and succeeds only
if both are reported as failures. For this, the test commands get a new one, `panic`. It is only in the test image.

**8. Evidence.** Each run makes a new folder, `target/on-target/<date and time>`, with `junit.xml` and one folder for
each test: `log.txt`, `commands.txt` and the screens as PNG. `--evidence <folder>` chooses another place. A folder that
has files in it is refused, and nothing is ever deleted.

**9. Dependencies.** `probe-rs` 0.32.0, `defmt-decoder` 1.0.0 and `object` 0.39. The newest `defmt-decoder`, 1.2.0,
would also move the firmware from `defmt` 1.0.1 to 1.2.0, so it is not used.

`probe-rs` cannot share our lock file with `serialport` 4.8.1, so **`serialport` moves to 4.10.1**.
`firmware-loader-cli` uses it too. Nothing else that is used today changes, except a package that `serialport` needs on
macOS.

**Not part of this change:** testing a release by its tag, the JSON report and the zip, uploading, `shell`, restoring
settings after a test, and the other tests.

## User interface

Coaster users will see no difference. Developers get a new command. A run that passes:

```text
$ cargo xtask on-target
Bootloader: target/thumbv6m-none-eabi/release/smartcoaster-bootloader
Test image: target/thumbv6m-none-eabi/test-image/smartcoaster-application
Evidence:   target/on-target/2026-12-31T15-04-10
Flashing the coaster and erasing its settings and history
HT-01 Start-up: passed in 5.1 s
1 passed, 0 failed
This is a trial run. A reset by the debug probe stood in for turning the power off and on
```

A run that fails, with exit code 1:

```text
HT-01 Start-up: FAILED in 5.1 s
  no wait screen within 5 s. The closest screen had 674 other pixels
  error in the log: 0.204661 Display flush failed
0 passed, 1 failed
```

The other forms:

```text
$ cargo xtask on-target --list
HT-01 Start-up (SYS-01)
$ cargo xtask on-target --only HT-99
Error: there is no test HT-99
$ cargo xtask on-target --self-check
...
Error message: reported as a failure, as it should be
Panic: reported as a failure, as it should be
```

`--bootloader <file>` and `--image <file>` use files that are built already.

## Why this option

- It is what DR-0001 decided, and the trial shows that it works on a coaster.
- A log that waits for its reader cannot lose an error without anyone knowing.
- With `--self-check`, anyone can show again that errors and panics are caught, on the coaster itself.
- Running HT-01 in CI keeps the program working when no coaster is at hand.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | No on-target tests |
| Call the `probe-rs` program instead of the library | No new crates | It holds the probe while it shows the log, so the screen could not be read at the same time |
| Let the firmware drop log messages when the buffer is full, as it does by itself | The firmware is never held up | An error could be dropped, and the test would pass |
| Read the log only between the steps of a test | No thread | The buffer could fill during a long command, and hold up the firmware |
| `defmt-decoder` 1.2.0 | Newest | It changes the logging code in the released firmware |
| A workspace of its own for this crate | `serialport` need not change | A second lock file, and the shared crates would be built with other versions than in the other tests |
| Provoke the panic by changing the processor's registers over SWD, as the trial did | No new command | It depends on the names that the compiler gives to functions |
| Leave out `--self-check` | Less code, no new command | That errors are caught would be shown once, by hand, and then only assumed |

## Consequences

- One new crate, one new command, and about 110 more packages in `Cargo.lock`, all for the computer.
- The `system` job in CI also tests this crate. It takes longer, mostly to build `probe-rs`. The `static` job lints it.
- The code that compares screens moves into a file of its own, so that this crate can use it too.
- `smartcoaster-sim` no longer needs the system package `libudev-dev`, and the new crate does not either.
- The release `.bin` files of the bootloader and application stay the same, byte for byte.
- Coasters in use, stored data and the update protocol do not change.
- **On the computer with the test coaster,** its owner must add a job that builds the bootloader, the test image and
  this program, and runs it. The pull request has the exact commands.

## Benefits

- The first automatic result from a real coaster, with one command.
- Later on-target tests only need to be written, not the tools for them.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Waiting for the log reader changes the timing of the firmware | Unlikely, minor | In the trial the buffer was never more than 8% full |
| If the program is killed, the firmware stops when the log buffer is full | Possible, minor | A reset cures it, and every run starts with one. A normal end sets the log back |
| The new `serialport` changes how `firmware-loader-cli` behaves | Unlikely, moderate | Its tests run on Linux. For Windows and macOS CI only builds it. Its changelog from 4.8.1 to 4.10.1 was read, and shows no change in how a port is opened or read |
| `probe-rs` changes between versions | Likely, minor | Only one file uses it |
| An error in the last milliseconds of the bootloader is missed | Possible, minor | The plan says so |
| Reading flash with the probe disturbs the firmware (OI-0018) | Possible, moderate | The program reads only RAM while the firmware runs. It verifies the flash before it starts the firmware |

## Verification

Tests come first, and are seen to fail:

| Test | What it shows |
|---|---|
| Tests of the runner | A test that fails, panics or takes too long is reported as failed, and the next one still runs. An error message, a panic, a restart and a damaged log each fail a test that is otherwise fine. An expected error does not |
| Tests of the log reader, on a pretend RAM | A buffer that wraps round, a restart, a full bootloader log, and that nothing is written to the bootloader's log |
| Tests of the evidence files and the options | The files are complete, a folder with files in it is refused, and wrong options are refused |
| SIM-OT, in `smartcoaster-sim` | HT-01 passes on the simulated coaster. An error message and a panic there fail a test |
| SIM-CLI, extended | `panic` stops the simulated coaster |

On the test coaster, with the final build: HT-01, HT-01 ten times in a row, and `--self-check`.

Also: all other tests, format, lint, `cargo deny`, all firmware builds, size and coverage checks, and a byte comparison
of the release `.bin` files with those of `main`.

**Will not be tested:** real loss of power, because the power of the test coaster cannot be switched yet. Other debug
probes than the Raspberry Pi Debug Probe. Windows and macOS.

## Changes to grounding documents

Applied after approval. REQUIREMENTS.md and UI_SPECIFICATION.md do not change.

````diff
diff --git a/AGENTS.md b/AGENTS.md
index b77530f..9f92f46 100644
--- a/AGENTS.md
+++ b/AGENTS.md
@@ -134,8 +134,10 @@ Dependencies already in use when this rule was added have not been reviewed.
 | Task | Command |
 |---|---|
 | Test a crate that runs on a computer | `cargo test -p smartcoaster-core` (also `smartcoaster-bootloader-core`, `smartcoaster-messages`, `smartcoaster-host-core`, `smartcoaster-shared-utils`, `smartcoaster-test-macros`) |
+| Test the on-target test program, without a coaster | `cargo test --profile sim -p smartcoaster-on-target`, on Linux |
 | Test the command-line tool | `cargo test -p firmware-loader-cli`, on Linux |
 | Test the whole application in a simulated coaster | `cargo test --profile sim -p smartcoaster-sim`, on Linux. The soak test takes about 5 minutes. To leave it out, add `-- --skip soak` |
+| Test a real coaster, when the developer asks | `cargo xtask on-target`. It erases the coaster's settings and history |
 | Test the web page | `cargo xtask wasm --release` and `cargo build -p smartcoaster-bootloader-sim`. Then, in `web-interface-tests`, `npm ci`, `npx playwright-core install chromium-headless-shell` and `npm test` |
 | Build the firmware | `cargo xtask build application` and `cargo xtask build bootloader` |
 | Build the application with the test commands | `cargo xtask build test-image`. Never release it |
diff --git a/docs/ARCHITECTURE.md b/docs/ARCHITECTURE.md
index 8c35772..c551008 100644
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ -132,6 +132,7 @@ flowchart TD
     tm["smartcoaster-test-macros<br/>requirement tags on tests"]
     blsim["smartcoaster-bootloader-sim<br/>simulated coaster in update mode, for tests"]
     appsim["smartcoaster-sim<br/>simulated coaster that runs the application, for tests"]
+    ot["smartcoaster-on-target<br/>tests on a real coaster"]
 
     app --> appcore
     app -- "image version" --> msgs
@@ -143,6 +144,8 @@ flowchart TD
     blcore --> msgs
     blsim --> blcore
     appsim --> appcore
+    ot --> appcore
+    ot -- "test commands" --> appsim
     core --> msgs
     cli --> core
     web -- "WASM build" --> core
@@ -168,6 +171,9 @@ without a coaster.
 flash. Tests control it through a serial port, with the commands in section 4 of the
 [verification plan](VERIFICATION_PLAN.md). It connects the tasks as `APP/main.rs` does, so keep the two in step.
 
+`smartcoaster-on-target` runs tests on a real coaster, through a debug probe and USB (section 6 of the verification plan).
+It shares the host's end of the test commands with `smartcoaster-sim`.
+
 ### 3.2 Application modules
 
 The modules are in `smartcoaster-core`. The last column shows what the application crate adds.
@@ -1065,7 +1071,7 @@ update tools send. `cargo xtask size` checks the built firmware against its flas
 `cargo xtask build test-image` builds the application with the test command interface, in a folder of its own, and
 `cargo xtask test-code` checks that a release has none of it. The test image is never released.
 `cargo xtask update-golden` rewrites the reference images of the screens. `cargo xtask coverage` checks that every
-requirement that is built has a test.
+requirement that is built has a test. `cargo xtask on-target` tests a real coaster.
 
 ```mermaid
 flowchart TD
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
index ab714cd..d6cdc76 100644
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -2,8 +2,8 @@
 
 How the firmware, host tools and web page are verified against [REQUIREMENTS.md](REQUIREMENTS.md).
 
-- **Status:** partly built. The off-device layers run in CI. The test image is built too. The on-target rig, its tests
-  and the release gate are not built yet.
+- **Status:** partly built. The off-device layers run in CI. The test image and the on-target test program are built too,
+  with the first on-target test, HT-01. The other on-target tests, the report and the release gate are not built yet.
 - **Off device:** four layers of automated tests that run in CI on every pull request.
 - **On target:** automated tests on a real coaster, connected by SWD and USB. A person starts them, and they produce a
   test report. A firmware release is published only if a CI check accepts that report.
@@ -198,6 +198,7 @@ extra command, `sim advance <seconds>`, moves its clock.
 | SIM-ERR | Scale and clock faults while monitoring, in settings and while calibrating; input must keep working. After a failed calibration it stops until a restart, until WGH-06 is built |
 | SIM-SOAK | At least 30 simulated days of random but repeatable input, with long visits to the settings, shared between four coasters that run side by side; no panic, no stall, no heap growth |
 | SIM-CLI | Every command in section 4.2; damaged, repeated and wrong requests |
+| SIM-OT | The on-target test program (section 6.1) with a simulated coaster: HT-01 passes, and an error message or a panic fails a test |
 
 **Firmware update and tools.** `smartcoaster-bootloader-sim` is a coaster in update mode: the real download loop, updater
 and start-up swap, with its flash in memory. After each transfer, the tests check which firmware it would start.
@@ -290,6 +291,7 @@ a CRC-16 of the line, up to the space before the `*`. It is CRC-16/IBM-3740, in
 | `led get` | The last 12 colours sent to the LEDs |
 | `tasks` | Time since each task last ran, and messages waiting in each channel |
 | `mem` | Heap used, peak and size, and stack peak and size. The simulated coaster cannot measure its stack |
+| `panic` | Make the firmware panic, to check that a test then fails. There is no reply |
 | `reset` | Restart the coaster |
 
 **How inputs are injected.** The three encoder lines have 5.1 kΩ pull-ups, and the contacts connect them to ground.
@@ -381,8 +383,9 @@ flowchart LR
   port. It passes the bootloader's port to `firmware-loader-cli` with `--port`.
 - **Physical set-up:** keep the coaster still, with nothing on it. Tests that need a load inject it.
 - **Test program:** a Rust crate in this workspace, `smartcoaster-on-target` (section 6.1).
-- **Known start:** each run erases the settings and history area (40 KB at `0x10FF6000`), then flashes the bootloader and
-  application. Tests that change settings restore them.
+- **Known start:** each run erases the settings and history area (40 KB at `0x10FF6000`) and the bootloader's state sector
+  (4 KB at `0x10010000`), and flashes the bootloader and application. An update that an earlier run left unfinished
+  therefore has no effect. Tests that change settings restore them.
 - **Real power cuts:** a USB hub whose power can be switched from the test program, for example with `uhubctl`. It may
   switch all its ports together, because everything on it goes off at the same time. Without one, SWD reset stands in for
   a power cycle. Points that matter:
@@ -401,20 +404,32 @@ flowchart LR
   connection also stops the firmware for 30 to 60 ms.
 - **Send each write at once.** `probe-rs` holds back writes until the next read. The program calls `flush()` after each
   write to an input, or a press can start late and last no time at all.
+- **The log is read all the time.** A thread reads it every few milliseconds. It makes the application wait when the log
+  buffer (1 KB) is full, so that no message is lost. It only looks at the bootloader's log and never writes to it, because
+  the application uses the same RAM afterwards. The last few milliseconds of the bootloader's log can be missed.
+- **What fails a test, besides its own checks:** an error-level message that the test does not expect, a panic, a hard
+  fault, a restart that the test did not ask for, and a log that is damaged or incomplete.
 - **Tests run one at a time, in a fixed order.** This is an ordinary binary with its own list of tests, not `cargo test`
   or `cargo nextest`, which would reconnect to the coaster for every test.
 - **Each test** is a function registered with its ID, requirement IDs, time limit and image (test or release). It gets a
   `Coaster` object with methods such as `click()`, `turn(n)`, `set_weight(g)`, `wait_for_screen(image)` and
   `power_cycle()`.
 - **Clean-up is automatic.** Before each test the program restores a known state: default settings, no faults, inputs let
-  go, simulated weight zero. A panic in a test is caught, recorded as a failure, and the run continues.
+  go, the real scale. It resets the coaster with the probe, which does all of this except the settings. Restoring those is
+  added with the first test that changes them. A panic in a test is caught, recorded as a failure, and the run continues.
+- **No old screens.** Before each reset the program overwrites `DISPLAY_MIRROR` and the marks of both logs in RAM. RAM
+  keeps its contents through a reset, so a test could otherwise accept a screen from before it.
 - **Shared code.** Message, log and settings types, reference images and image comparison come from the same crates as the
   off-device tests, so there is no second copy to maintain.
 - **Two connections behind one trait.** `Coaster` works over USB serial to a real coaster, or over a pseudo-terminal to the
   simulated one. The SIM tests in section 3.5 use it in CI.
-- **Output:** the JSON report and JUnit file (section 8.2), and the evidence zip.
+- **Output:** the JSON report and JUnit file (section 8.2), and the evidence zip. So far, there is a folder with the
+  JUnit file and, for each test, the log, the commands and replies, and the screens as PNG. The JSON report and the zip
+  are not built yet.
+- **Checking the program itself:** `--self-check` makes a real coaster log an error and then panic. It succeeds only if
+  the program reports both as failures.
 - **Trying things by hand:** `cargo xtask on-target shell` opens an interactive prompt that accepts the section 4 commands
-  and can save the display as a PNG.
+  and can save the display as a PNG. It is not built yet.
 - **Selecting tests:** `--only HT-04` runs one test. Such a report is a trial, which the gate refuses.
 
 ### 6.2 Operating the release image over SWD
@@ -514,7 +529,7 @@ flowchart LR
 |---|---|---|---|
 | `static` | ST-1, ST-5 and ST-6 | Every pull request, push to `main` and tag | 5 min |
 | `unit and component` | UT, CT, UI, XFR | Same | 5 min |
-| `system` | SIM, CLI | Same | 10 min |
+| `system` | SIM, CLI, and the tests of the on-target test program | Same | 10 min |
 | `web` | WEB | Same | 5 min |
 | `build` | ST-2, then ST-3 and ST-4 on the files it built; stores the release files and the test image | Same | As today |
 | `release` | Creates the draft, as today, and adds `SHA256SUMS` covering the release files and the test image | `v*` tag, after all the jobs above | 1 min |
@@ -559,8 +574,9 @@ The list of required tests comes from the tagged source, not from the report, so
 
 **Other rules:**
 
-- `cargo xtask on-target --image <file>` runs the suite on any local build. Such a report is marked as a trial, and the
-  gate refuses it.
+- `cargo xtask on-target`, with no tag, builds the bootloader and test image from the working folder and runs the suite on
+  them. `--bootloader <file>` and `--image <file>` use files that are built already. Such a report is marked as a trial,
+  and the gate refuses it.
 - `cargo xtask on-target check <report>` runs the gate's checks locally, using the same code.
 - `web-interface-v*` releases need the `web` job, but no on-target report.
 
````

## Amendment: a build for ARM Linux

*Status: Accepted by the project owner on 2026-12-31, relayed by the coordinator (decision 0049). The developer
asked for this build when approving the record, on 2026-12-31. How it is done, below, is new.*

The computer with the test coaster is a Raspberry Pi 5. A cloud computer with an x86 processor must be able to build the
test program for it.

**Decision.** `cargo xtask build on-target` builds the program for `aarch64-unknown-linux-musl`. The file has everything
in it, so it does not depend on the libraries of the computer that runs it. The linker, `rust-lld`, comes with Rust, so
only `rustup target add aarch64-unknown-linux-musl` is needed. There is no new dependency.

The `system` job in CI builds it too, and keeps the file for download with the name `smartcoaster-on-target-arm64`.

```text
$ cargo xtask build on-target
Building the on-target test program for 64-bit ARM Linux...
✓ Built target/aarch64-unknown-linux-musl/sim/smartcoaster-on-target
```

The reference images are part of the program. It needs only the two firmware files beside it:

```text
smartcoaster-on-target --bootloader smartcoaster-bootloader --image smartcoaster-application
```

| Alternative | Why it was not adopted |
|---|---|
| `aarch64-unknown-linux-gnu` with the system package `gcc-aarch64-linux-gnu` | Another package to install, and a file that may not start on a computer with an older C library |
| `cross` or `cargo-zigbuild` | A new tool to review, for a build that Rust can do by itself |
| Only build on the Raspberry Pi | Takes over 8 minutes there, and a cloud computer could not test its own build |

**Risk.** The cross build from an x86 computer can only be tried in CI. The same build was tried on a Raspberry Pi 5.

## Amendment: stricter checks

*Status: Accepted by the project owner on 2026-12-31, relayed by the coordinator (decision 0049).*

A review found three ways in which a test could pass although it saw too little. Each of them now fails the test:

| What happens | Message |
|---|---|
| The part of the program that reads the log panics. Before, no later test read the log | `the log could not be read, because the program panicked: ...` |
| The application's log is not found, or has no message. Every normal start logs some | `the application logged nothing, so its errors cannot be seen` |
| The right screen was sent to the display, but the display is off | `no wait screen within 5 s. The closest screen had 0 other pixels, but the display was off` |

The next test reads the log again after such a panic.

A `DEFMT_LOG` in the shell could also leave the error messages out of the firmware. `cargo xtask build test-image` and
`cargo xtask on-target` now always build with `info`, the level in `.cargo/config.toml`. Other builds still follow the
shell.

**Alternative.** `force = true` in `.cargo/config.toml` would do the same for every build, but a developer could then no
longer choose a level in the shell.

**Changes to grounding documents:** section 6.1 and HT-01 in VERIFICATION_PLAN.md, and *Logging* in section 10 of
ARCHITECTURE.md.
