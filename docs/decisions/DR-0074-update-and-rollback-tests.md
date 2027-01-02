# DR-0074: Test updates, interrupted installation and rollback on a coaster, and recover it after each test

| | |
|---|---|
| **Status** | Approved, with an [amendment](#amendment-empty-the-bootloaders-log-during-a-transfer) and [amendment 2](#amendment-2-wait-longer-for-the-old-bootloader-in-rt-04) |
| **Date proposed** | 2027-01-02 |
| **Approved by** | Paul Hampson, 2027-01-02 |
| **Requirements** | BOOT-03, BOOT-04, BOOT-05, BOOT-06, BOOT-07, BOOT-09, BOOT-10, BOOT-12, BOOT-13, HOST-01, HOST-02, HOST-04, NVM-02. No status changes |
| **Related** | Adds to [DR-0064](DR-0064-release-image-tests.md). Is meant to close OI-0011 and OI-0024, and follows the rule in OI-0018. No new dependencies |

## Context

The bootloader that receives firmware over USB has never been tested on a coaster by the test program (OI-0011). If an
update goes wrong there, users cannot repair their coaster without a debug probe. Section 7.2 of the verification plan
lists five tests for it. This change adds them: RT-04 (update), RT-05 (damaged or too large image), RT-06 (interrupted
transfer), RT-07 (interrupted installation) and RT-08 (rollback).

What limits the choice:

- These tests replace the firmware and reset the coaster in the middle of it. A run must still leave a working coaster,
  with nobody there to help.
- The release files must not change for a test.
- The test computer is a small ARM computer that builds nothing.
- Power cannot be switched, so a reset by the debug probe stands in for a power cut.

**A throwaway trial** ran once on a coaster with PCB revision 1 on 2027-01-02, with a release build of commit `0660357`:

| Question | Result |
|---|---|
| Can the coaster always be recovered? | In all 7 cases tried, a new connection over SWD worked at once. Flashing and comparing took 24 s, and the wait screen came 0.6 s after the start. The cases: bootloader erased, random, or zero after its first 256 bytes; application erased or random; state sector random; random data being installed |
| Update from v2026.1.0, with its bootloader | Transfer 128 s, installation 55 s. The new application ran |
| Update with the new bootloader | Transfer 42 s |
| 10 resets while installing | The new application ran afterwards. Not known: how many of the resets came before the end of the installation |
| Read flash just after a reset, while the processor is halted in its boot ROM | It gives only zeros. The trial's own comparisons failed because of this. Flashing still worked afterwards |

In a repeated update without resets, read in another way, all 268,256 bytes of the installed application were right.

**Not shown:** recovery from the flash fault in OI-0018, which the trial did not cause. The RP2040 starts from a ROM that
cannot be changed, and SWD does not need any firmware, so no contents of flash can lock the debug probe out.

## Decision

Add the five tests to the run with `--release`. After each of them, the program puts the coaster back and checks it.

```mermaid
flowchart TD
    start["Install what the test starts from"] --> test["Test"]
    test -- "passed, failed or panicked" --> rec["Recover: stop the tool, flash the release files,<br/>compare, erase stored data"]
    rec --> see{"Wait screen<br/>within 5 s?"}
    see -- yes --> next["Next test"]
    see -- no --> stop["The test fails, and<br/>no other test is started"]
```

**1. Recovery.** As in the diagram. It is part of the program that runs the tests, so a test cannot forget it. If the
whole program is cut off, the next run starts by flashing the coaster, as every run does.

**2. The tests:**

| Test | Starts from | Steps, and when it passes |
|---|---|---|
| RT-04 | v2026.1.0, bootloader and application, with settings and 20 drinks stored in its format | The application starts. Hold the button, and run the tool. The new application is installed, byte for byte, and its wait screen appears. The settings and the 20 drinks are all there. The menu shows the stored LED brightness, and does not offer update mode |
| RT-05 | The release | The size is announced as 2 MB and one byte: the tool reports that the file is too large, and the coaster has asked for no chunk. Then the hash is announced wrongly: the tool reports that the firmware was rejected. The installed application starts, and has not changed |
| RT-06 | The release | Reset after a third of the transfer: the old application starts and has not changed. A second transfer succeeds. Then stop the tool after a third of a transfer. Without a reset, a second one succeeds |
| RT-07 | The release's bootloader and the application of v2026.1.0 | Install the release's application, and reset 10 times, spread over the 55 s. The progress that the bootloader stores must show that each reset came before the end, and that it goes on from there. Then the application is right byte for byte, and its wait screen appears |
| RT-08 | The release | Install the fixture application, and see it count. Reset. The bootloader puts the release's application back: it is right byte for byte, and its wait screen appears. It does so again after one more reset |

**3. The real tool and the real port.** The program starts `firmware-loader-cli` with `--port`. Only in RT-05 is there
something between the two: a relay that changes the announced size or hash. It uses a pseudo-terminal from `serialport`,
which the program uses already. The tool itself refuses a file that is too large, and always sends the right hash, so it
cannot make the coaster refuse.

**4. The other image in RT-06** is the release's application with 256 more bytes at its end. It runs in the same way, so
its screens and log can be checked, and a comparison of the flash shows which of the two is installed.

**5. The fixture application** is a new crate, `smartcoaster-never-confirms`. It counts in RAM, and does nothing else.
The program reads the count over SWD. CI builds it and runs `clippy` on it. It is not in the `release` job.

**6. Reading flash.** The program resets the coaster, lets it run to the first instruction of the bootloader with a
breakpoint there, and reads then. Flash can be read at that point, and nothing writes to it. This is the first thing that
will be tried on the coaster. If it does not work, a change to this record will be proposed.

**7. Files.** Three new options, needed by a run with `--release` that includes one of these tests:

- `--previous <folder>`: the two `.bin` and two `.elf` files of release v2026.1.0. The program holds their SHA-256 and
  refuses others.
- `--loader <file>`: the command-line tool. `cargo xtask on-target` builds it if it is not given.
- `--never-confirms <file>`: the fixture's ELF file. It is built in the same way.

`cargo xtask build on-target` builds the last two for the ARM computer too. For that, `firmware-loader-cli` gets a feature
`libudev`, which is on by default. Released tools do not change. The ARM build is without it, because it needs a system
library.

**Not part of this change:** real power cuts, downloading files by tag, the JSON report, and RT-10 and RT-11.

## User interface

Coaster users will see no difference, and the command-line tool's output does not change. Developers get new output from
the test program. Now, a run with `--release` has four tests. Afterwards, with times that are estimates:

```text
$ cargo xtask on-target --release release-files --previous v2026.1.0
Release:    release-files
Commit:     0660357523...
Previous:   v2026.1.0
Evidence:   target/on-target/2027-01-02T15-04-10
Flashing the coaster and erasing its settings and history
RT-01 Identity: passed in 3.1 s
RT-02 Start-up and use: passed in 300.4 s
RT-03 Enter update mode: passed in 10.2 s
RT-04 Update over USB: passed in 215.0 s
  the coaster was recovered in 54 s
RT-05 Damaged or too large image: passed in 25.3 s
  the coaster was recovered in 54 s
RT-06 Interrupted transfer: passed in 230.6 s
  the coaster was recovered in 54 s
RT-07 Interrupted installation: passed in 118.9 s
  resets after 3%, 11%, 20%, 29%, 38%, 47%, 56%, 65%, 74% and 83% of the installation
  the coaster was recovered in 54 s
RT-08 Rollback: passed in 124.2 s
  the coaster was recovered in 54 s
RT-09 USB identity: passed in 8.4 s
9 passed, 0 failed
This is a trial run. A reset by the debug probe stood in for turning the power off and on
```

Examples of failures:

```text
RT-05 Damaged or too large image: FAILED in 24.8 s
  the tool did not report a failure: Firmware transfer completed - please wait for device to load firmware and boot
  the coaster was recovered in 54 s
RT-07 Interrupted installation: FAILED in 190.0 s
  the installed application is wrong at 0x1002a000
  the coaster was not recovered: no wait screen within 5 s. No whole screen was read
RT-08 Rollback: not run, because the coaster was not recovered
```

Wrong use:

```text
$ cargo xtask on-target --release release-files
Error: RT-04 and RT-07 need --previous
$ cargo xtask on-target --release release-files --previous old
Error: old/smartcoaster-application.bin is not the file of release v2026.1.0
```

New lines in `--help`:

```text
  --previous <folder>      With --release: the .bin and .elf files of both images of release v2026.1.0
  --loader <file>          With --release: the command-line tool, firmware-loader-cli
  --never-confirms <file>  With --release: ELF file of the application that never confirms its start
```

## Why this option

- Recovery does not depend on the test, on the firmware, or on USB. It uses the one path that the trial showed to work.
- The same tool, port and steps are used as by a user. Only the one thing that a user cannot cause is changed on its way.
- Comparing every byte finds a fault in the installation that a working start screen would hide.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | The bootloader would be released without a test of its main job |
| Each test puts the coaster back itself | Quicker: only what changed is put back | A test that fails half-way would leave it broken |
| Start the installation by writing flash over SWD | Saves 42 s in RT-07 | Does not test what the bootloader writes itself |
| Ten separate updates in RT-07, with one reset each | Shows which reset did the damage | About 15 minutes longer, and never continues an installation twice |
| A few hand-made machine instructions as the fixture | No new crate, and no file to send | Hard to read and review |
| A build of the application with a switch that leaves out the confirmation | Shows real screens | A switch in the product that exists only to break it |
| Change the tool so that it can send a wrong hash | No relay | Adds a harmful option to a tool that users have |
| Drinks and settings entered through the screens of v2026.1.0 | Written by the old firmware itself | A drink needs a load on the scale. The old firmware can also lose input |

## Consequences

- A run with `--release` needs the files of v2026.1.0, and takes about 24 minutes instead of 7.
- There is one more crate, and CI has two more short steps.
- After the next release, RT-04 must update from that one. It keeps the v2026.1.0 bootloader for the check of the menu.
- The firmware, stored data and update protocol do not change.

## Benefits

- The update, and the way back from a bad one, are tested before each release on the files that users install.
- OI-0011 and OI-0024 can be closed if the tests pass.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The coaster is not recovered | Unlikely, serious | The program stops and says so. The next run flashes it again. In the trial it worked 7 times out of 7 |
| The flash chip stops answering (OI-0018) | Unlikely, serious | Flash is read only at one safe point. If it happens, the run stops. It was cured by hand before |
| A reset is not a power cut: the chip finishes the sector that it is working on | Certain, moderate | The plan and the results say so. Needs a USB hub with switched power |
| The stored data of RT-04 is not exactly what v2026.1.0 writes | Unlikely, moderate | It is written with the code that reads the old format, and v2026.1.0 starts with it before the update |
| Flash wears out | Unlikely, minor | About 10 erases of each sector for a run. The chip is made for about 100,000 |

## Verification

Tests come first, and are seen to fail:

| Test | What it shows |
|---|---|
| Tests of the runner, with a pretend coaster | It is recovered after a pass, a failure and a panic. If that fails, the test fails and the rest are not run |
| Tests of RT-04 to RT-08, with a pretend coaster | Each passes when all is right, and fails for each thing that it checks: a tool that reports the wrong result, a wrong byte, lost settings or drinks, update mode in the menu, a chunk that was asked for, a reset after the end, a fixture that does not run, no way back |
| Tests of the relay | Only the announced size or hash changes, also if a message arrives in pieces |
| Tests of the files and options | Wrong or missing files are refused |
| Plan check, extended | Section 9 of the plan names each new test for its requirements |

On the test coaster, with release builds of the final commit: all nine RT tests, and the HT tests, because they share the
code. Because of the time limit of the test bench, this is split into several runs.

**Will not be tested:** real loss of power, a finger on the button, and the release's own build of the command-line tool.
The tool is built from the same source for the ARM computer.

## Changes to grounding documents

REQUIREMENTS.md and UI_SPECIFICATION.md do not change. OI-0011 and OI-0024 are closed once the tests have passed on a
coaster, and OI-0018 gets what the trial found. Applied after approval:

````diff
diff --git a/AGENTS.md b/AGENTS.md
index b54ecd7..1f43340 100644
--- a/AGENTS.md
+++ b/AGENTS.md
@@ -139,8 +139,8 @@ Dependencies already in use when this rule was added have not been reviewed.
 | Test the command-line tool | `cargo test -p firmware-loader-cli`, on Linux |
 | Test the whole application in a simulated coaster | `cargo test --profile sim -p smartcoaster-sim`, on Linux. The soak test takes about 5 minutes. To leave it out, add `-- --skip soak` |
 | Test a real coaster, when the developer asks | `cargo xtask on-target`. It erases the coaster's settings and history |
-| Test release files on a real coaster, when the developer asks | `cargo xtask on-target --release <folder>`. It erases the same. Section 6.1 of the verification plan lists the files |
-| Build the on-target test program for a Raspberry Pi | `rustup target add aarch64-unknown-linux-musl`, then `cargo xtask build on-target` |
+| Test release files on a real coaster, when the developer asks | `cargo xtask on-target --release <folder> --previous <folder>`. It erases the same, and replaces the firmware several times. Section 6.1 of the verification plan lists the files |
+| Build the on-target test program, and the files it needs, for a Raspberry Pi | `rustup target add aarch64-unknown-linux-musl`, then `cargo xtask build on-target` |
 | Test the web page | `cargo xtask wasm --release` and `cargo build -p smartcoaster-bootloader-sim`. Then, in `web-interface-tests`, `npm ci`, `npx playwright-core install chromium-headless-shell` and `npm test` |
 | Build the firmware | `cargo xtask build application` and `cargo xtask build bootloader` |
 | Build the application with the test commands | `cargo xtask build test-image`. Never release it |
diff --git a/docs/ARCHITECTURE.md b/docs/ARCHITECTURE.md
index 74c9265..e309f34 100644
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ -133,6 +133,7 @@ flowchart TD
     blsim["smartcoaster-bootloader-sim<br/>simulated coaster in update mode, for tests"]
     appsim["smartcoaster-sim<br/>simulated coaster that runs the application, for tests"]
     ot["smartcoaster-on-target<br/>tests on a real coaster"]
+    nc["smartcoaster-never-confirms<br/>application for the rollback test, never released"]
 
     app --> appcore
     app -- "image version" --> msgs
@@ -146,6 +147,9 @@ flowchart TD
     appsim --> appcore
     ot --> appcore
     ot -- "test commands" --> appsim
+    ot -- "update messages" --> msgs
+    ot -. "runs" .-> cli
+    ot -. "installs" .-> nc
     core --> msgs
     cli --> core
     web -- "WASM build" --> core
@@ -172,7 +176,9 @@ flash. Tests control it through a serial port, with the commands in section 4 of
 [verification plan](VERIFICATION_PLAN.md). It connects the tasks as `APP/main.rs` does, so keep the two in step.
 
 `smartcoaster-on-target` runs tests on a real coaster, through a debug probe and USB (section 6 of the verification plan).
-It shares the host's end of the test commands with `smartcoaster-sim`.
+It shares the host's end of the test commands with `smartcoaster-sim`. For the tests of updates, it runs
+`firmware-loader-cli`, and installs `smartcoaster-never-confirms`. That is an application that only counts, and never tells
+the bootloader that it has started.
 
 ### 3.2 Application modules
 
diff --git a/docs/RELEASE_PROCESS.md b/docs/RELEASE_PROCESS.md
index 551e9f6..e2d1d13 100644
--- a/docs/RELEASE_PROCESS.md
+++ b/docs/RELEASE_PROCESS.md
@@ -31,7 +31,8 @@ How to make a firmware release or publish the web page, and what is checked on t
 3. **Push the tag** for that commit on `main`: `v` and the package version. CI makes a draft release.
 4. **Complete the release notes.** List the four versions, and say whether the bootloader changed.
 5. **Test the files on a coaster and publish,** as section 8.2 of the [verification plan](VERIFICATION_PLAN.md) says.
-   `cargo xtask on-target --release <folder>` tests the downloaded files of the draft.
+   `cargo xtask on-target --release <folder> --previous <folder>` tests the downloaded files of the draft. The second
+   folder has the four firmware files of release v2026.1.0, from which the update is tested.
    The parts of it that are marked as Planned in [REQUIREMENTS.md](REQUIREMENTS.md) do not exist yet.
 6. **Merge a pull request** that sets the development versions, soon after step 3. They follow the last full release,
    also after an alpha, beta or release candidate. Until then, `check-version` fails for other pull requests.
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
index 4837bd5..9e6c97d 100644
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -3,8 +3,8 @@
 How the firmware, host tools and web page are verified against [REQUIREMENTS.md](REQUIREMENTS.md).
 
 - **Status:** partly built. The off-device layers run in CI. The test image and the on-target test program are built too,
-  with the on-target tests HT-01 to HT-04, HT-07, HT-09 to HT-11, HT-17, RT-01, RT-02, RT-03 and RT-09. The other
-  on-target tests, the report and the release gate are not built yet.
+  with the on-target tests HT-01 to HT-04, HT-07, HT-09 to HT-11, HT-17 and RT-01 to RT-09. The other on-target tests, the
+  report and the release gate are not built yet.
 - **Off device:** four layers of automated tests that run in CI on every pull request.
 - **On target:** automated tests on a real coaster, connected by SWD and USB. A person starts them, and they produce a
   test report. A firmware release is published only if a CI check accepts that report.
@@ -457,6 +457,17 @@ flowchart LR
   give addresses and the texts of the log, and must be from the same build. `--commit <hash>` gives the commit that the
   files must be from. The expected versions come from the source of the test program. Without `--release`, the HT tests
   run.
+- **Files for RT-04 to RT-08:** `--loader <file>` is the command-line tool. `--never-confirms <file>` is the ELF file of
+  the fixture application (section 7.2). `--previous <folder>` has the files of the previous release. The program knows
+  their SHA-256, and refuses others. `cargo xtask on-target` builds the first two. `cargo xtask build on-target` builds
+  them for the Raspberry Pi.
+- **Recovery:** RT-04 to RT-08 replace the firmware. After each of them, whether it passed, failed or panicked, the
+  program stops the command-line tool, flashes the release files again, compares them, erases the settings, history and
+  state sector, and waits for the wait screen. If that does not work, the test fails and no other test is started. A run
+  that is cut off leaves the coaster as it was at that moment. The next run starts by flashing it, which needs only SWD.
+- **Reading flash:** only while the processor is halted at the first instruction of the bootloader. Flash can be read
+  there, and nothing writes to it. The program resets the coaster to get there. In the boot ROM, flash reads as zeros, and
+  while the application runs it may be writing (OI-0018).
 - **Selecting tests:** `--only HT-04` runs one test. Such a report is a trial, which the gate refuses.
 
 ### 6.2 Operating the release image over SWD
@@ -527,16 +538,19 @@ These use the exact files to be released, controlled only by SWD and USB.
 | RT-01 | Identity | SHA-256 of each file matches `SHA256SUMS`; the About screen shows the package version, the versions of the application and bootloader, the commit with no local changes, the release tag and the licence |
 | RT-02 | Start-up and use | Starts to the wait screen; every 30 s for 5 minutes, the menu opens, scrolls over its first page and closes, and each screen matches its reference; no panic |
 | RT-03 | Enter update mode | Holding the button enters it after 2 s ± 0.2 s, and it stays; releasing after 1 s starts the application; choosing it in the menu enters it, and a reset then starts the application; screens match their references |
-| RT-04 | Update over USB | Flash the previous release, set some settings and history, then update with `firmware-loader-cli`. The new version runs and the data is kept. With the bootloader of v2026.1.0, the menu does not offer update mode |
-| RT-05 | Damaged or too large image | A wrong hash is refused, the tool reports failure, and the old application still runs. An image announced as one byte over 2 MB is refused before any chunk |
+| RT-04 | Update over USB | Flash the previous release, both bootloader and application, with settings and history in the format that it uses, and start it. Then update with `firmware-loader-cli`. The new application is installed and runs, and the settings and history are kept. With the bootloader of v2026.1.0, the menu does not offer update mode |
+| RT-05 | Damaged or too large image | A wrong hash is refused, the tool reports failure, and the old application still runs. An image announced as one byte over 2 MB is refused before any chunk. The test changes the announced hash or size on its way from the tool to the coaster |
 | RT-06 | Interrupted transfer | Reset part-way through; the old application still runs and a second attempt succeeds. Stop the tool part-way through; a second attempt succeeds without a reset |
-| RT-07 | Interrupted installation | Reset at 10 points during the swap; the coaster always ends with a working application |
-| RT-08 | Rollback | Install a test application that never confirms it started; after the next reset the previous version runs |
+| RT-07 | Interrupted installation | Reset at 10 points during the swap of one update from the previous application. The stored progress shows that each reset was during the swap. The new application is then installed without a wrong byte, and runs |
+| RT-08 | Rollback | Install a test application that never confirms it started, and see it run. After the next reset the previous version is installed again and runs, also after one more reset |
 | RT-09 | USB identity | In update mode the coaster appears within 5 s as a serial device with the expected IDs and names, and its port opens. Before that, no such device is there |
 | RT-10 | Display holds its data line | Over SWD, work the display pins by hand until the display holds SDA low, then reset. The application starts and the screen is right. With SDA pulled low while the application runs, the other tasks keep running |
 | RT-11 | Clock chip holds its data line | Over SWD, work the clock's pins by hand until the clock chip holds SDA low, then reset. The application starts and the time is right. With SDA held low while the application runs, the other tasks keep running, and the time comes back when it is let go |
 
-RT-08 needs a small fixture application, kept in the repository and never released.
+RT-08 uses a small fixture application, `smartcoaster-never-confirms`. It is kept in the repository and never released.
+
+An SWD reset does not turn off the flash chip, which finishes the erase or write that it has started. RT-06 and RT-07
+therefore do not test a sector that is only partly erased or written, as a real power cut can leave it.
 
 ## 8. CI and the release gate
 
@@ -559,7 +573,7 @@ flowchart LR
 | `unit and component` | UT, CT, UI, XFR | Same | 5 min |
 | `system` | SIM, CLI, and the tests of the on-target test program | Same | 10 min |
 | `web` | WEB | Same | 5 min |
-| `build` | ST-2, then ST-3 and ST-4 on the files it built; stores the release files and the test image | Same | As today |
+| `build` | ST-2, then ST-3 and ST-4 on the files it built; stores the release files, the test image and the other files for the on-target tests | Same | As today |
 | `release` | Creates the draft, as today, and adds `SHA256SUMS` covering the release files. The test image is added with step 2 of section 8.2 | `v*` tag, after all the jobs above | 1 min |
 | `publish` | Checks the on-target report, then publishes the draft | Started by hand for a tag | 2 min |
 
````

## Amendment: empty the bootloader's log during a transfer

**Status:** Approved by Paul Hampson, 2027-01-02.

Writing the tests showed two things that the changes above leave out.

**1. The bootloader's log.** The bootloader logs two messages for each of about 1,000 parts of an image. Its log buffer has
1 KB, and what does not fit is lost. The plan says that the program never writes to this log, so nothing empties the
buffer. The program would then report a log that is not whole, and every test with a transfer would fail.

The program will mark what it has read as read, but only while the command-line tool runs. The reason for the old rule
stays valid: the application uses the same RAM afterwards. The bootloader waits at least 0.1 s between its last message to
the tool and the start of the application, and the program stops writing within about 0.03 s. It also stops before it resets
the coaster.

| Alternative | Why not |
|---|---|
| Accept a log that is not whole during a transfer | An error of the bootloader could be lost |
| Log less in the bootloader, or give it a larger buffer | Changes the bootloader only for a test |

**Risk:** the test computer is held up for more than 0.1 s at that moment, and the write changes 4 bytes of the
application's RAM. Unlikely. It could fail a test, but not harm the coaster, and only after an image was refused: a new
image takes 55 s to install first.

**2. Section 9 of the plan.** RT-07 shows BOOT-11, that the coaster starts the application after any reset. RT-04 shows the
part of BOOT-09 about older bootloaders. The table names neither.

```diff
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
-  buffer (1 KB) is full, so that no message is lost. It only looks at the bootloader's log and never writes to it, because
-  the application uses the same RAM afterwards. The last few milliseconds of the bootloader's log can be missed.
+  buffer (1 KB) is full, so that no message is lost. It only looks at the bootloader's log and does not write to it, because
+  the application uses the same RAM afterwards. The one exception is while the command-line tool sends an image: the
+  program then empties the buffer, which would be full after a few parts. The last few milliseconds of the bootloader's log
+  can be missed.
-| BOOT-09 | UI-MENU, UI-SET, CT-APP, CT-STO, XFR, SIM-SET | RT-03 |
+| BOOT-09 | UI-MENU, UI-SET, CT-APP, CT-STO, XFR, SIM-SET | RT-03, RT-04 |
-| BOOT-11 | UT-BUS, CT-RTC | RT-10, RT-11 |
+| BOOT-11 | UT-BUS, CT-RTC | RT-07, RT-10, RT-11 |
```

## Amendment 2: wait longer for the old bootloader in RT-04

**Status:** Approved by Paul Hampson, 2027-01-02.

On the first run on a coaster, RT-04 failed before it sent anything: "no serial port with USB IDs 1209:4004 within 5 s". The
coaster was recovered. The port did come, just after the test had given up.

The 5 s are counted from the restart, so the time for which the button is held is part of them. That suits the new
bootloader, but not the one of v2026.1.0, from which RT-04 starts:

| Bootloader | Button held until update mode starts | Port after the restart |
|---|---|---|
| New | 2 s (BOOT-01) | 2.60 s, once in the trial |
| v2026.1.0 | 4.55 s to 4.56 s ([DR-0043](DR-0043-time-the-button-hold-by-the-clock.md)) | 5.09 s, once in the trial. Later than 5 s in this run |

**Change:** in RT-04 only, the program waits up to 8 s for the port. That leaves about 3 s after the hold, as with the new
bootloader. All other tests, and RT-09 with its limit of 5 s from the plan, stay as they are. No other document changes.

This does not hide a fault of the release: the limit is for the old bootloader, which coasters in use keep, and whose
long hold is known (BOOT-01). A bootloader that needs longer than 8 s still fails.

| Alternative | Why not |
|---|---|
| Keep 5 s | RT-04 would fail, or pass by chance |
| Start update mode by writing the bootloader's state over SWD | Users hold the button. The test would leave that out |
| Wait 8 s in every test | Would also give a release's own bootloader more time than it needs |
