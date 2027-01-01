# DR-0064: Test the release files on a coaster: identity, start-up, update mode and USB

| | |
|---|---|
| **Status** | Approved, with two amendments that are also approved: [update mode from the menu](#amendment-update-mode-from-the-menu) and [time to settle before the menu check](#amendment-2-give-the-coaster-time-to-settle-before-the-menu-check) |
| **Date proposed** | 2027-01-01 |
| **Approved by** | Paul Hampson, 2027-01-01 |
| **Requirements** | BOOT-01, BOOT-02, BOOT-03, SET-02, SET-12, SYS-10, SYS-13. No status changes |
| **Related** | Adds to [DR-0054](DR-0054-on-target-test-program.md). Uses the inputs of [DR-0020](DR-0020-encoder-input-override.md). OI-0011 and OI-0014 stay open. Adds OI-0024 |

## Context

The on-target test program has one test, HT-01, and it runs on the test image. Nothing yet tests the files that users
get. Section 7.2 of the verification plan lists tests for those, controlled only by SWD and USB. This change adds four of
them: RT-01 (identity), RT-02 (start-up and use), RT-03 (enter update mode) and RT-09 (USB identity).

What limits the choice:

- The files must be exactly the ones to be released. They have no test commands, and must not change for a test.
- The bootloader has no `DISPLAY_MIRROR`, but RT-03 must compare its screens.
- Nothing makes the `SHA256SUMS` file that RT-01 and section 8.2 of the plan need.
- A run must need nobody at the coaster.

A throwaway trial ran once on a coaster with PCB revision 1 on 2027-01-01, with a release build of commit `92e4150`. Power
could not be switched, so each start was a reset by the debug probe. Times are from the moment that the button was pressed.

| Question | Result |
|---|---|
| Flash the `.bin` files, erase and verify | 53 s |
| Button held from the start, 3 times | Hold message from 0.07 s. Update screen from 2.03 to 2.04 s, and still there at 5 s |
| Button let go at 1.0 s, 3 times | Hold message from 0.07 s, then the application's wait screen |
| Bootloader screens, read from its memory | Every screen was found, and matched its reference image in all pixels. One look takes about 22 ms. Pictures from a camera showed the same hold and update messages |
| USB | The bootloader's port was there 0.5 to 0.7 s after the 2 s, with the right names. With the application running there was none |
| Menu, turned and pressed over SWD | 4 rounds. Each screen matched within 0.05 s |
| About screen | It had the right versions, commit `92e4150`, `No tag` and the licence |

## Decision

Add the option `--release <folder>`. It flashes the files in that folder and runs the RT tests. Without it, the program
runs the HT tests, as today.

```mermaid
flowchart LR
    sums["SHA256SUMS"] --> rt1["RT-01"]
    bin[".bin files"] -- "flashed" --> c["Coaster"]
    bin -- "SHA-256" --> rt1
    elf[".elf files"] -- "addresses, log texts" --> prog["Test program"]
    prog -- "SWD: button, encoder,<br/>screens, log" --> c
    c -- "USB identity" --> prog
```

**1. The files.** The folder has the files of a release, with their names there: `smartcoaster-bootloader` and
`smartcoaster-application`, each as `.bin` and `.elf`, and `SHA256SUMS`. The `.bin` files are flashed, because those are
what users install. The `.elf` files only say where things are in memory, and how to read the log. The program refuses
to start if an `.elf` file does not hold the same bytes as its `.bin` file.

**2. `SHA256SUMS`.** The `release` job in CI makes it for the seven files of the release and attaches it to the draft.
Section 8.1 of the plan already asks for this. The test image is left for the change that tests a release by its tag.

**3. Input.** The program works the button and encoder through their pin registers, as section 6.2 of the plan says. To
hold the button from the start, it stops the processor with a data watchpoint when the bootloader sets up the button's
pin, pulls the line low, and lets it go on.

**4. Bootloader screens.** The bootloader's display driver keeps its picture in memory, in the data of its display task.
The `.elf` file says where that data is. The program reads it, and looks for the reference image in it. The bootloader
logs an error if it cannot send a picture to the display, and that fails the test. So the bootloader does not change.

**5. The tests:**

| Test | Passes when |
|---|---|
| RT-01 Identity | The SHA-256 of all four files is in `SHA256SUMS`. The whole About screen is right: the versions of the package, application and bootloader, the commit with no mark for local changes, the release tag, and the licence |
| RT-02 Start-up and use | The wait screen appears within 5 s. Every 30 s for 5 minutes, the menu opens at its first item, every item of its first page is reached in both directions, and `Exit` leads back to the wait screen. All screens match |
| RT-03 Enter update mode | Button held: the hold message is still there at 1.8 s. The update screen is there by 2.2 s. Then the button is let go, and the screen stays until 4 s. Then, after a reset, let go at 1 s: the hold message, then the application's wait screen within 5 s of the reset |
| RT-09 USB identity | With the application running, there is no USB device of the bootloader. In update mode, one appears within 5 s as a serial port that opens, with IDs `1209:4004`, manufacturer `SmartCoaster` and product `SmartCoaster Bootloader` |

The expected versions, licence and tag come from the source that the test program was built from, not from the files that
it tests. `--commit <hash>` gives the expected commit. `cargo xtask on-target --release <folder>` adds the commit that is
checked out.

**6. What fails every test** stays as it is: an unexpected error message, a panic, a hard fault, an unexpected restart,
and a log that is damaged or empty. In update mode, the log of the bootloader must have a message, because the application
does not run.

**7. In CI,** RT-01 and RT-02 also run on the simulated coaster. It has no bootloader and no USB, so RT-03 and RT-09 run
there only against a pretend coaster that does what each check needs to see.

**No new dependency.** The program gets the SHA-256 from the command `sha256sum`, which is on every Linux computer.

**Not part of this change:** the other RT tests, testing a release by its tag, the JSON report, and real power cuts.

## User interface

Coaster users will see no difference. Developers get a new option. A run that passes:

```text
$ cargo xtask on-target --release release-files
Release:    release-files
Commit:     92e4150d0c75f104b26a91e937ae77331cb98634
Evidence:   target/on-target/2027-01-01T15-04-10
Flashing the coaster and erasing its settings and history
RT-01 Identity: passed in 3.1 s
RT-02 Start-up and use: passed in 300.4 s
RT-03 Enter update mode: passed in 10.2 s
RT-09 USB identity: passed in 8.4 s
4 passed, 0 failed
This is a trial run. A reset by the debug probe stood in for turning the power off and on
```

Examples of failures:

```text
RT-01 Identity: FAILED in 0.2 s
  smartcoaster-application.bin is not the file in SHA256SUMS
RT-03 Enter update mode: FAILED in 2.3 s
  no waiting-for-firmware screen within 2.2 s. The closest screen had 674 other pixels
RT-09 USB identity: FAILED in 9.1 s
  the USB product is "SmartCoaster Test", not "SmartCoaster Bootloader"
```

Wrong use:

```text
$ cargo xtask on-target --release release-files
Error: cannot read release-files/SHA256SUMS: No such file or directory (os error 2)
Error: smartcoaster-application.elf and smartcoaster-application.bin are not from the same build
$ cargo xtask on-target --only RT-01
Error: RT-01 needs --release
$ cargo xtask on-target --list
HT-01 Start-up (SYS-01)
RT-01 Identity (SET-12, SYS-13)
RT-02 Start-up and use (SET-02)
RT-03 Enter update mode (BOOT-01, BOOT-02, SYS-10)
RT-09 USB identity (BOOT-03)
```

The new lines in `--help`:

```text
  --release <folder>   Test the files of a release instead: .bin and .elf of both images, and SHA256SUMS
  --commit <hash>      With --release: the commit that the files must be from
```

## Why this option

- It tests what users install, byte for byte, and the release files do not change.
- The expected values do not come from the files under test, so a wrong file cannot agree with itself.
- The parts that were in doubt were tried on a coaster first.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | Nothing tests the released files |
| Give the bootloader a `DISPLAY_MIRROR` | The same way of reading screens as in the application, and it shows what the display accepted | It changes the bootloader only for a test, and takes 1 KB of its memory. It could not check a bootloader that is released already |
| Find the bootloader's picture by searching all of its memory | Does not depend on the name of a task | About 0.2 s for each look, which is too slow to measure the 2 s |
| Take pictures of the display with a camera | Shows the real panel | Needs more equipment, and cannot be compared pixel by pixel |
| Flash the `.elf` files | Less code | Users install the `.bin` files |
| Start update mode by writing the bootloader's state sector | No watchpoint | Does not test the button. RT-03 is about the button |
| The crate `sha2` instead of the command | Works without the command | A new dependency to review, for one line of work |
| Read the expected commit and versions from the files | No `--commit` | The test would compare the files with themselves |

## Consequences

- The program gets one new option for the folder and one for the commit. HT-01 and its command do not change.
- `SHA256SUMS` is a new file in each release, made by a new step in the `release` job.
- A run with `--release` takes about 7 minutes, and erases the settings and history.
- The release `.bin` files, coasters in use, stored data and the update protocol do not change.
- Releases up to v2026.1.0 cannot be tested this way, because they have no `DISPLAY_MIRROR` and no `SHA256SUMS`.
- If the bootloader's display task gets another name, the program stops and says so. The new name is then a one-line change.

## Benefits

- The first tests of the files that users get.
- The pieces that the other RT tests need: input over SWD, update mode, and the bootloader's port.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The bootloader's picture is right in memory but wrong on the panel | Unlikely, moderate | A failed transfer is logged and fails the test. Looking at the panel stays a manual check |
| The tested files are not the ones that are published | Unlikely, serious | RT-01 compares them with `SHA256SUMS`. Checking the published files again is part of the release gate, which is not built yet |
| The `SHA256SUMS` step in CI fails | Unlikely, minor | It runs only for a `v*` tag, so it is tried by hand first, on files with the same names. If it fails, no draft is made |
| A short delay on the computer moves the moment when the button is let go | Possible, minor | The limits are 0.2 s on both sides of the 2 s. In the trial the screen came 0.04 s after the 2 s |
| `sha256sum` is missing on another system | Possible, minor | The program says so. The test computer runs Linux |

## Verification

Tests come first, and are seen to fail:

| Test | What it shows |
|---|---|
| Tests of the runner, with a pretend coaster | Each of the four tests passes when all is right, and fails for each thing that it checks: a wrong file, a wrong version or commit, a menu item that does not appear, update mode too early, too late or not at all, no start after letting go, a wrong USB name, an old or missing port |
| Tests of the bootloader's screen, on pretend memory | The picture is found wherever it is, and the closest one is given if it is not there |
| Tests of the release folder and the options | A missing file, a wrong sum, and `.elf` and `.bin` files that do not belong together are refused or reported |
| Plan check, extended | Section 9 of the plan names each new test for its requirements |
| SIM-OT, extended | RT-01 and RT-02 pass on the simulated coaster |

On the test coaster, with release builds of the final commit: all four tests, and RT-03 and RT-09 repeated. HT-01 is also
run again, because it shares the code.

**Not checked:** the bootloader's `Starting up...` message after letting go. It stays in memory for only about 0.1 s before
the application uses that memory, so a slow moment on the computer could miss it. UI-BOOT checks how it looks.

**Will not be tested:** real loss of power, a finger on the button, what the panel shows, and the `release` job itself,
which runs only for a tag.

## Changes to grounding documents

REQUIREMENTS.md, ARCHITECTURE.md and UI_SPECIFICATION.md do not change.

Applied after approval:

````diff
diff --git a/AGENTS.md b/AGENTS.md
index 0471535..b54ecd7 100644
--- a/AGENTS.md
+++ b/AGENTS.md
@@ -139,6 +139,7 @@ Dependencies already in use when this rule was added have not been reviewed.
 | Test the command-line tool | `cargo test -p firmware-loader-cli`, on Linux |
 | Test the whole application in a simulated coaster | `cargo test --profile sim -p smartcoaster-sim`, on Linux. The soak test takes about 5 minutes. To leave it out, add `-- --skip soak` |
 | Test a real coaster, when the developer asks | `cargo xtask on-target`. It erases the coaster's settings and history |
+| Test release files on a real coaster, when the developer asks | `cargo xtask on-target --release <folder>`. It erases the same. Section 6.1 of the verification plan lists the files |
 | Build the on-target test program for a Raspberry Pi | `rustup target add aarch64-unknown-linux-musl`, then `cargo xtask build on-target` |
 | Test the web page | `cargo xtask wasm --release` and `cargo build -p smartcoaster-bootloader-sim`. Then, in `web-interface-tests`, `npm ci`, `npx playwright-core install chromium-headless-shell` and `npm test` |
 | Build the firmware | `cargo xtask build application` and `cargo xtask build bootloader` |
diff --git a/docs/RELEASE_PROCESS.md b/docs/RELEASE_PROCESS.md
index 614e41d..551e9f6 100644
--- a/docs/RELEASE_PROCESS.md
+++ b/docs/RELEASE_PROCESS.md
@@ -31,6 +31,7 @@ How to make a firmware release or publish the web page, and what is checked on t
 3. **Push the tag** for that commit on `main`: `v` and the package version. CI makes a draft release.
 4. **Complete the release notes.** List the four versions, and say whether the bootloader changed.
 5. **Test the files on a coaster and publish,** as section 8.2 of the [verification plan](VERIFICATION_PLAN.md) says.
+   `cargo xtask on-target --release <folder>` tests the downloaded files of the draft.
    The parts of it that are marked as Planned in [REQUIREMENTS.md](REQUIREMENTS.md) do not exist yet.
 6. **Merge a pull request** that sets the development versions, soon after step 3. They follow the last full release,
    also after an alpha, beta or release candidate. Until then, `check-version` fails for other pull requests.
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
index 49b273f..73f8fc9 100644
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -3,7 +3,7 @@
 How the firmware, host tools and web page are verified against [REQUIREMENTS.md](REQUIREMENTS.md).
 
 - **Status:** partly built. The off-device layers run in CI. The test image and the on-target test program are built too,
-  with the first on-target test, HT-01. The other on-target tests, the report and the release gate are not built yet.
+  with the on-target tests HT-01, RT-01, RT-02, RT-03 and RT-09. The other on-target tests, the report and the release gate are not built yet.
 - **Off device:** four layers of automated tests that run in CI on every pull request.
 - **On target:** automated tests on a real coaster, connected by SWD and USB. A person starts them, and they produce a
   test report. A firmware release is published only if a CI check accepts that report.
@@ -201,7 +201,7 @@ extra command, `sim advance <seconds>`, moves its clock.
 | SIM-ERR | Scale and clock faults while monitoring, in settings and while calibrating; input must keep working. After a failed calibration it stops until a restart, until WGH-06 is built. The faults are read from the error log after a restart, then cleared through the menu |
 | SIM-SOAK | At least 30 simulated days of random but repeatable input, with long visits to the settings, shared between four coasters that run side by side; no panic, no stall, no heap growth |
 | SIM-CLI | Every command in section 4.2; damaged, repeated and wrong requests |
-| SIM-OT | The on-target test program (section 6.1) with a simulated coaster: HT-01 passes, and an error message or a panic fails a test |
+| SIM-OT | The on-target test program (section 6.1) with a simulated coaster: HT-01, RT-01 and RT-02 pass, and an error message or a panic fails a test |
 
 **Firmware update and tools.** `smartcoaster-bootloader-sim` is a coaster in update mode: the real download loop, updater
 and start-up swap, with its flash in memory. After each transfer, the tests check which firmware it would start.
@@ -354,6 +354,10 @@ flowchart LR
 
 The capture shows what the coaster sent to the display. It does not show that the panel lit up (section 10).
 
+**The bootloader** has no mirror. Its display driver keeps the picture in the data of the display task, and the ELF file
+says where that is. The test program looks for the reference image there. The bootloader logs an error if it cannot send a
+picture, and that fails the test.
+
 ## 6. On-target test rig
 
 ```mermaid
@@ -438,6 +442,11 @@ flowchart LR
   the program reports both as failures.
 - **Trying things by hand:** `cargo xtask on-target shell` opens an interactive prompt that accepts the section 4 commands
   and can save the display as a PNG. It is not built yet.
+- **Release files:** `--release <folder>` runs the RT tests on the files of a release: `smartcoaster-bootloader` and
+  `smartcoaster-application`, each as `.bin` and `.elf`, and `SHA256SUMS`. It flashes the `.bin` files. The `.elf` files
+  give addresses and the texts of the log, and must be from the same build. `--commit <hash>` gives the commit that the
+  files must be from. The expected versions come from the source of the test program. Without `--release`, the HT tests
+  run.
 - **Selecting tests:** `--only HT-04` runs one test. Such a report is a trial, which the gate refuses.
 
 ### 6.2 Operating the release image over SWD
@@ -466,7 +475,7 @@ line low, and continues. This needs no address from the bootloader's ELF file. T
 `DEMCR` (`0xE000EDFC`) is set.
 
 Tests that only need update mode could instead write the bootloader's "update requested" value (`0xE0`) to its state
-sector at `0x10010000`. That has not been tried (OI-0015).
+sector at `0x10010000`. This works on a coaster (OI-0015), but does not test the button.
 
 All of the values in the table were tried on a coaster with PCB revision 1
 ([DR-0020](decisions/DR-0020-encoder-input-override.md)).
@@ -505,15 +514,15 @@ These use the exact files to be released, controlled only by SWD and USB.
 
 | ID | Test | Pass when |
 |---|---|---|
-| RT-01 | Identity | SHA-256 of each file matches the build job; the About screen shows the package version, the versions of the application and bootloader, and the commit |
-| RT-02 | Start-up and use | Starts to the wait screen; the menu opens, scrolls and closes; no panic in 5 minutes |
-| RT-03 | Enter update mode | Holding the button for 2 s enters it; releasing after 1 s starts the application; screens match their references |
+| RT-01 | Identity | SHA-256 of each file matches `SHA256SUMS`; the About screen shows the package version, the versions of the application and bootloader, the commit with no local changes, the release tag and the licence |
+| RT-02 | Start-up and use | Starts to the wait screen; every 30 s for 5 minutes, the menu opens, scrolls over its first page and closes, and each screen matches its reference; no panic |
+| RT-03 | Enter update mode | Holding the button enters it after 2 s ± 0.2 s, and it stays; releasing after 1 s starts the application; screens match their references |
 | RT-04 | Update over USB | Flash the previous release, set some settings and history, then update with `firmware-loader-cli`. The new version runs and the data is kept |
 | RT-05 | Damaged or too large image | A wrong hash is refused, the tool reports failure, and the old application still runs. An image announced as one byte over 2 MB is refused before any chunk |
 | RT-06 | Interrupted transfer | Reset part-way through; the old application still runs and a second attempt succeeds. Stop the tool part-way through; a second attempt succeeds without a reset |
 | RT-07 | Interrupted installation | Reset at 10 points during the swap; the coaster always ends with a working application |
 | RT-08 | Rollback | Install a test application that never confirms it started; after the next reset the previous version runs |
-| RT-09 | USB identity | The coaster appears as a serial device with the expected names |
+| RT-09 | USB identity | In update mode the coaster appears within 5 s as a serial device with the expected IDs and names, and its port opens. Before that, no such device is there |
 | RT-10 | Display holds its data line | Over SWD, work the display pins by hand until the display holds SDA low, then reset. The application starts and the screen is right. With SDA pulled low while the application runs, the other tasks keep running |
 
 RT-08 needs a small fixture application, kept in the repository and never released.
@@ -540,7 +549,7 @@ flowchart LR
 | `system` | SIM, CLI, and the tests of the on-target test program | Same | 10 min |
 | `web` | WEB | Same | 5 min |
 | `build` | ST-2, then ST-3 and ST-4 on the files it built; stores the release files and the test image | Same | As today |
-| `release` | Creates the draft, as today, and adds `SHA256SUMS` covering the release files and the test image | `v*` tag, after all the jobs above | 1 min |
+| `release` | Creates the draft, as today, and adds `SHA256SUMS` covering the release files. The test image is added with step 2 of section 8.2 | `v*` tag, after all the jobs above | 1 min |
 | `publish` | Checks the on-target report, then publishes the draft | Started by hand for a tag | 2 min |
 
 The on-target suite (HT and RT) is not a CI job. Its time target is 90 minutes. All times are targets to design towards,
@@ -586,6 +595,8 @@ The list of required tests comes from the tagged source, not from the report, so
 - `cargo xtask on-target`, with no tag, builds the bootloader and test image from the working folder and runs the suite on
   them. `--bootloader <file>` and `--image <file>` use files that are built already. Such a report is marked as a trial,
   and the gate refuses it.
+- Until testing by tag is built, download the files of the draft into a folder, check out the tag, and run
+  `cargo xtask on-target --release <folder>`. This is a trial too.
 - `cargo xtask on-target check <report>` runs the gate's checks locally, using the same code.
 - `web-interface-v*` releases need the `web` job, but no on-target report.
 
````

## Amendment: update mode from the menu

*Status: Approved by Paul Hampson, 2027-01-01. Proposed on the same day.*

After this record was written, [DR-0063](DR-0063-start-update-mode-from-the-menu.md) added update mode to the settings menu,
and added two checks to RT-03 in the verification plan. This record does not have them.

**Decision.** RT-03 gets the first one now:

| Check | In this change |
|---|---|
| Choosing update mode in the menu enters it, and a reset then starts the application | Yes. Over SWD, the test opens Device & System, chooses `Update Mode`, sees that `No` is highlighted, chooses `Yes`, and waits up to 5 s for the update screen. The restart that the coaster then makes by itself is expected. After a reset by the debug probe, the wait screen must appear within 5 s. All screens match their references |
| The menu does not offer it with the bootloader of v2026.1.0 | No. It moves to RT-04, which starts from the previous release. UI-MENU already checks that menu on a computer |

BOOT-09 is added to the requirements of RT-03. `--list` then shows
`RT-03 Enter update mode (BOOT-01, BOOT-02, BOOT-09, SYS-10)`. RT-03 takes about 10 s longer.

**Why.** The second check needs the bootloader of another release on the coaster. The folder for `--release` has only the
files of one. RT-04 needs the previous release anyway, and an update over USB leaves the old bootloader in place.

| Alternative | Why it was not adopted |
|---|---|
| Both checks now, with the old bootloader as one more file | A file that is not in the release would have to be fetched and checked, and the coaster flashed twice more. RT-04 has to solve the same |
| Neither now | RT-03 would pass without all that the plan asks of it, and the menu option would not be tested on the release files |

**Risk.** Until RT-04 is built, nothing checks on a coaster that an old bootloader hides the option. OI-0024 records it.
When v2026.1.0 is no longer the previous release, RT-04 must still use its bootloader for this check.

**Test first:** the pretend coaster gets a menu with update mode. RT-03 must fail if the option is missing, if `Yes` is
highlighted first, if update mode does not start, and if a reset leads back to it.

**Changes to grounding documents,** applied after approval, in section 7.2 of VERIFICATION_PLAN.md:

```diff
-| RT-03 | ... a reset then starts the application; the menu does not offer it with the bootloader of v2026.1.0; screens match their references |
+| RT-03 | ... a reset then starts the application; screens match their references |
-| RT-04 | ... The new version runs and the data is kept |
+| RT-04 | ... The new version runs and the data is kept. With the bootloader of v2026.1.0, the menu does not offer update mode |
```

## Amendment 2: give the coaster time to settle before the menu check

*Status: Approved by Paul Hampson, 2027-01-01. Proposed on the same day.*

**What was found.** RT-03 passes when it runs after RT-02, but failed both times that it ran on its own. The highlight
stayed on `No` when the test turned the encoder to `Yes`. The log of the coaster says
`Application channel is full during HMI message send - skipping input`.

This is a bug in the application, not in the test. The drink monitor reads no messages until the scale has given its first
steady weight. Each input is such a message, and there is room for 20. When they are used up, further input is lost.

| | Coaster with erased settings (RT-03 alone) | After RT-02 |
|---|---|---|
| The noise of the scale | Must be measured first | Is stored |
| The drink monitor starts to read | 2.5 s after the application starts | 1.2 s after |
| The menu check makes more than 20 messages by | 2.1 s after | 2.1 s after |
| Result | Input lost | Nothing lost |

A user can meet it by turning the encoder quickly just after the power comes on. The input after that works again.

**Decision.** Before it opens the menu, RT-03 waits until 4 s after the wait screen appears. Nothing else in the test
changes, and no limit gets longer. The bug is
[#128](https://github.com/paulhampson/smart-coaster-fw/issues/128), which a comment in the test names, and is fixed in a
change of its own. That fix takes the wait out again, so that RT-03 then checks it.

**Why.** RT-03 is about update mode. The release gate accepts no expected failures for RT tests, so RT-03 cannot be marked
as one.

| Alternative | Why it was not adopted |
|---|---|
| Fix the bug first, and merge this change after it | It would be the better test from the start, but the release tests would wait for a change to the drink monitor |
| Fix the bug in this change | It is a change to the firmware with a purpose of its own, so it needs its own record |
| Leave RT-03 as it is | It passes only when RT-02 ran before it |

**Risk.** Until the fix, no release test notices that input is lost just after the start. The issue records it.

**Test first:** the pretend coaster loses input in the first seconds after a start. RT-03 must fail on it without the wait,
and pass with it. On the coaster, RT-03 must pass on its own, twice, and with the other three tests.

No grounding document changes.
