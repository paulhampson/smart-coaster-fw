# DR-0025: Build a test image that takes the test commands over USB

| | |
|---|---|
| **Status** | Approved, with an [amendment](#amendment-forget-the-last-request-when-the-port-closes) |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Requirements** | SYS-09, SYS-10 and SYS-11 change from Planned to Implemented |
| **Related** | Carries out [DR-0004](DR-0004-test-commands-over-usb-serial.md). Uses the commands from [DR-0015](DR-0015-simulated-coaster-and-system-tests.md) and the encoder override from [DR-0020](DR-0020-encoder-input-override.md). Closes OI-0004 and OI-0005. Dependency review: [embassy-usb](../dependency-review/embassy-usb.md), which needs approval too |

## Context

The simulated coaster already understands the test commands. A real coaster does not, because no firmware offers them
over USB. The on-target tests need that. Three questions are still open:

- **OI-0004:** does it answer within 1 second during flash erases and heavy load, and come back after a reset?
- **OI-0005:** how does it share USB with the planned features NVM-10 and NVM-11?
- **ST-4:** how does CI show that a release has no test commands in it?

What limits the choice:

- What a released coaster does must not change.
- Some `embassy-usb` types cannot be sent to another executor.
- DR-0020 found that the encoder can rest with both contacts closed. The command code only knows "pull low" and "let go",
  which cannot turn such an encoder.

A throwaway trial of this design was built, but not run on a coaster. The sizes below come from it. With the release
settings, its application `.bin` was the same as that of `main`, byte for byte.

## Decision

Add a feature, `test-cli`, to the application, and a second build of it called the **test image**. The test image adds a
USB serial port and the tasks behind it.

```mermaid
flowchart LR
    host["Computer"] <-- "USB serial" --> usb["usb_task"]
    subgraph hp["Test image only, high priority"]
        usb <--> cmd["command_task<br/>commands from<br/>smartcoaster-core"]
        obs["observer_task<br/>keeps the state<br/>for status"] --> cmd
    end
    cmd -- "override" --> pins["Button and<br/>encoder pins"]
    cmd -- "replace readings,<br/>faults" --> hooks["hooks<br/>scale, clock, LEDs,<br/>run times"]
    pins --> tasks["The eight tasks<br/>of the application"]
    hooks <--> tasks
```

**1. Where it joins the application.** `main.rs` passes its scale, clock, LEDs and tasks through a few small functions in
`hooks.rs`. In a release they give back what they were given, and compile to nothing. In the test image they come from
`test_cli/hooks.rs`, and let the commands see and change things. The rest of `main.rs` is the same for both.

**2. Changes to the shared command code**, also used by the simulated coaster:

- `enc` reads the real level of both lines, overrides both, and lets go when that adds no step (DR-0020).
- `status` does not wait more than 0.5 s for the storage. If it must, it gives `layout=-`.
- `mem` also gives the size of the stack, so that a test can work out how much is spare.
- Requests are put together from bytes in one place, with a limit on their length.

**3. USB.** The names and numbers are those in DR-0004. If the computer stops reading, the reply is dropped after 0.5 s,
so that the coaster is not stuck. `reset` first takes the coaster off the USB bus. The RP2040 keeps its USB connection
when only the processor restarts, so otherwise the computer would not notice until the application starts again. This
comes from reading the code of `embassy-rp`, and point 8 checks it.

**4. Heap and stack.** The test image counts the most heap ever used. The stack is filled with a known value at start-up,
with the `paint-stack` feature of `cortex-m-rt`, which is already in use.

**5. Sharing USB (OI-0005).** One USB device, to which each feature adds its own interface. The port for test commands
comes last. NVM-10 and NVM-11 then have the same interface numbers in the release and in the test image, and test tools
take the last port. Nothing is built for this now. When NVM-10 or NVM-11 is built, the release will start USB, and the
test commands will still be only in the test image. The RP2040 has 15 endpoints in each direction besides the control one,
and a serial port uses 2 in and 1 out, so there is room.

**6. Building it.** `cargo xtask build test-image`, also in CI, which keeps the files. The test image has its own build
profile, `test-image`, with the same settings as a release. Its files go into their own folder, so a test image cannot be
left where a release is expected.

**7. ST-4.** `cargo xtask test-code <image>` looks for the text `test_cli` in the ELF file. The debug information in that
file names every module, also of code that was merged into other functions. The check runs on the bootloader and
application in the CI job that builds them. It also runs on the test image, where the text **must** be there. That shows
that the check can find it.

**8. Trying it on a coaster.** After approval, the test image is run on a coaster with PCB revision 1, with a script that
measures:

| Question | Passes when |
|---|---|
| Do `version` and `status` answer? | Both give correct replies, with the right USB names |
| Replies during flash erases | The slowest `version` and `status` reply takes less than 1 s, while settings and history are written and cleared |
| Replies under load | The same with a full history being read, which happens after each start, and with weights changing |
| Reset | The port goes and comes back after `reset` and after an SWD reset, 10 times each |
| Inputs and screen | `btn` and `enc` have the right effect, and `display dump` gives the right screen |

The script is not kept. The test program of section 6.1 of the plan replaces it. The measured values go into the pull
request and OI-0004. If something fails, SYS-09 stays Planned until it is solved.

## User interface

None. Users will see no difference, because the test image is never released. Its screens and LEDs are those of a release.
Only developers see the following.

**USB names of the test image** (new):

```text
Manufacturer: SmartCoaster    Product: SmartCoaster Test    ID 1209:4004
```

**Two replies** on a real coaster (new, with example values):

```text
> 1 version
< 1 : version=0.3.1 commit=2e8b33d build=test pcb=1 *….
< 1 ok *….
> 2 mem
< 2 : heap-used=9120 heap-peak=9840 heap-size=16384 *….
< 2 : stack-peak=10480 stack-size=229536 *….
< 2 ok *….
```

**`cargo xtask test-code`** (new):

```text
$ cargo xtask test-code application
✓ smartcoaster-application has no test command code
$ cargo xtask test-code test-image
✓ The test image has test command code, so the check can find it
```

```text
$ cargo xtask test-code application
Error executing command: smartcoaster-application has test command code: 'test_cli' is in target/thumbv6m-none-eabi/release/smartcoaster-application
```

## Why this option

- The release is proved to be unchanged, not only expected to be.
- The commands are the same code that CI tests in the simulated coaster.
- `status` keeps its promise to answer when the storage is stuck. Without the time limit it would wait for ever.
- ST-4 can be seen to work, because the test image must fail it.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | No on-target tests |
| `#[cfg]` at each place in `main.rs` instead of `hooks.rs` | One file less | About ten pairs of nearly equal lines, spread over the file. Harder to see that a release is unaffected |
| A separate crate for the test image | Nothing of it in the application crate | A second copy of the start-up code, so the tests would not test the real one |
| Build the test image into the release folder, and rename it | The first build is several minutes shorter | A test image could be taken for a release |
| ST-4 looks only at function names | Smaller search | Misses code that the compiler merged into other functions |
| Test commands on the same port as NVM-10 and NVM-11 | One port | Two kinds of messages to tell apart, and the release would have to know about test commands |
| Test commands first, later features after them | The test program always takes interface 0 | The features would have other interface numbers in the test image than in the release |
| A second VID and PID for the test image | Clear to tell apart | Already decided in DR-0004 |

## Consequences

- `main.rs` changes in a few places, with no effect on the release `.bin`.
- A new task must be passed through `hooks`, or `tasks` does not list it.
- The test image uses about 293 KB of flash and 41 KB of static RAM. The release uses 211 KB and 34 KB.
- CI gets one more build in the `build` job, which runs beside the others. The jobs in it no longer share one cache.
- The first local build of the test image takes several minutes, because its folder has its own copy of the dependencies.
- Coasters, stored data, the update protocol and the host tools do not change.

## Benefits

- The on-target tests can start.
- A release with test commands in it cannot pass CI.
- A stuck storage or display task can be examined over USB.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A flash erase or history read delays replies past 1 s | Possible, moderate | Measured on a coaster before this is merged. Nothing else depends on it yet |
| The test image behaves differently from the release, because of USB interrupts and the filled stack | Possible, moderate | The release image has its own tests (RT) |
| A computer sends other text to the port. Some do this to look for modems | Possible, minor | What is not a request is ignored |
| `firmware-loader-cli` is pointed at the test image | Possible, minor | It gets no answer and times out. The tool is told the port by the user |
| Someone installs the test image on their own coaster | Unlikely, minor | It is a CI file, not part of a release. It works as a coaster, and can be updated in the normal way |
| The names are removed from the release files one day, so ST-4 finds nothing | Unlikely, serious | The check fails if the names are missing |

## Verification

Tests come first, and are seen to fail:

| Test | Requirements |
|---|---|
| SIM-CLI, extended: `enc` with lines that rest low, an odd number of steps, `status` while the storage is held, requests split over packets, too long or damaged, recorded LED colours and task times | SYS-09 |
| SIM-CLI, `display dump`, which exists already | SYS-10 |
| Unit tests of `cargo xtask test-code`: text found, not found, and names removed | SYS-11 |
| ST-4 on the real files. It is also run once on a release build with the feature turned on, which it must refuse | SYS-11 |

Also: all other tests, format, lint with and without the feature, `cargo deny`, all firmware builds, size and coverage
checks, a byte comparison of the release `.bin` with that of `main`, and the run on a coaster in point 8.

**Will not be tested:** Windows and macOS computers. Real power loss, because the power of the test coaster cannot be
switched yet. USB together with NVM-10 or NVM-11, which do not exist.

## Changes to grounding documents

Applied after approval. UI_SPECIFICATION.md does not change. The changes that depend on the run on a coaster are made only
if it passes: the status of SYS-09, the row of OI-0004, which gets the measured values, and the sentence "The time it
takes over USB has not been measured" in section 5 of the plan, which gets the measured time.

````diff
diff --git a/AGENTS.md b/AGENTS.md
index 794bec4..b77530f 100644
--- a/AGENTS.md
+++ b/AGENTS.md
@@ -139,4 +139,6 @@ Dependencies already in use when this rule was added have not been reviewed.
 | Test the web page | `cargo xtask wasm --release` and `cargo build -p smartcoaster-bootloader-sim`. Then, in `web-interface-tests`, `npm ci`, `npx playwright-core install chromium-headless-shell` and `npm test` |
 | Build the firmware | `cargo xtask build application` and `cargo xtask build bootloader` |
+| Build the application with the test commands | `cargo xtask build test-image`. Never release it |
+| Check that a release has no test commands, after building | `cargo xtask test-code application` and `cargo xtask test-code bootloader` |
 | Build the command-line tool | `cargo xtask build firmware-loader-cli` |
 | Build the web page module | `cargo xtask wasm --release` |
diff --git a/docs/ARCHITECTURE.md b/docs/ARCHITECTURE.md
index d0500c4..2bc96b8 100644
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ -59,5 +59,6 @@ flowchart LR
 ```
 
-Only the bootloader uses USB data. The application does not start the USB peripheral.
+Only the bootloader uses USB data. The application does not start the USB peripheral, except in the test image, which
+takes test commands over it (section 9).
 
 ## 2. Hardware
@@ -75,5 +76,5 @@ flowchart LR
         gpio["GPIO"]
         qspi["QSPI flash interface"]
-        usbp["USB (bootloader only)"]
+        usbp["USB (bootloader and test image)"]
     end
     oled["SH1106 OLED<br/>128 x 64"]
@@ -179,5 +180,5 @@ The modules are in `smartcoaster-core`. The last column shows what the applicati
 | `rtc` | Reads and sets the clock and shares the time. | - |
 | `storage` | Flash access, settings and the consumption log. | The flash device `NV_STORAGE`, and where the log is in flash |
-| `test_cli` | The commands that system tests use. Compiled only with the `test-cli` feature, which no released image has. | Nothing yet |
+| `test_cli` | The commands that system tests use. Compiled only with the `test-cli` feature, which no released image has. | In the test image only: the USB serial port, the overrides of the input pins, and the heap and stack measurements. `hooks.rs` is where the test image joins in. In a release it does nothing |
 
 The arrows show which modules use code from which others.
@@ -298,5 +299,6 @@ channels. Code that uses the scale does not need to know which it has.
 ## 4. Tasks and executors
 
-The application uses [Embassy](https://embassy.dev/) and runs eight tasks on core 0. Two executors give two
+The application uses [Embassy](https://embassy.dev/) and runs eight tasks on core 0. The test
+image has three more, all with high priority: `command_task`, `usb_task` and `observer_task`. Two executors give two
 priority levels.
 
@@ -1008,4 +1010,6 @@ A hard fault in the bootloader resets the device.
 `cargo xtask` wraps the build, flash, run and attach commands for each target, and creates the `.bin` files that the
 update tools send. `cargo xtask size` checks the built firmware against its flash limits and static RAM baseline.
+`cargo xtask build test-image` builds the application with the test command interface, in a folder of its own, and
+`cargo xtask test-code` checks that a release has none of it. The test image is never released.
 `cargo xtask update-golden` rewrites the reference images of the screens. `cargo xtask coverage` checks that every
 requirement that is built has a test.
@@ -1021,5 +1025,5 @@ flowchart TD
         ut["unit and component<br/>unit tests, screen images,<br/>firmware transfers"]
         sys["system<br/>command-line tool tests"]
-        fw["build<br/>bootloader, application, size check"]
+        fw["build<br/>bootloader, application, test image,<br/>size check, test code check"]
         cli["build-loader-cli-multi<br/>Linux, Windows, macOS"]
         wasm["build-wasm<br/>web page + latest released firmware"]
diff --git a/docs/OPEN_ITEMS.md b/docs/OPEN_ITEMS.md
index d57c447..0cf5418 100644
--- a/docs/OPEN_ITEMS.md
+++ b/docs/OPEN_ITEMS.md
@@ -12,5 +12,5 @@ IDs always increase and are never reused. Closed items stay in the table.
 | OI-0003 | Choose a USB hub that can switch off power for the test rig, and check that it really cuts power (verification plan, section 6). | Open | 2026-12-28 | | |
 | OI-0004 | The USB command interface has not been tried on a coaster. Check that it answers within 1 second during flash erases and heavy load, and that it reconnects after a reset (verification plan, section 4). | Open | 2026-12-29 | | |
-| OI-0005 | The planned USB features NVM-10 and NVM-11 will also need the application's USB connection. Decide how the test image offers both them and the test commands. | Open | 2026-12-29 | | |
+| OI-0005 | The planned USB features NVM-10 and NVM-11 will also need the application's USB connection. Decide how the test image offers both them and the test commands. | Closed | 2026-12-29 | 2026-12-30 | Each feature adds its own interface to one USB device. In the test image, the port for test commands comes last ([DR-0025](decisions/DR-0025-usb-test-image.md)). |
 | OI-0006 | The kinds of `clippy` finding that existed when the lint check was added are allowed by name in `[lints.clippy]` in each crate's `Cargo.toml`. Fix them and shorten the lists as the code gets tests. | Open | 2026-12-29 | | |
 | OI-0007 | `cargo deny` reports unsound, unmaintained and yanked crates without failing. They include `heapless`, `circular-buffer`, `static_cell` and `chrono`. Check whether any affects the coaster or the tools, and update or replace them. | Open | 2026-12-29 | | |
diff --git a/docs/REQUIREMENTS.md b/docs/REQUIREMENTS.md
index 1a0f036..5682592 100644
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
@@ -185,7 +185,7 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 | SYS-07 | The menu library shall provide a builder that handles menus starting with a section heading. | Planned | `simple-embedded-graphics-menu/TODO.md`. A workaround is in place. |
 | SYS-08 | Consumption calculations shall have automated tests, run in CI. | Implemented | `CORE/drink_monitor/calculations.rs`, tested in `smartcoaster-core/tests/drink_calculations.rs` |
-| SYS-09 | A test build shall provide a command interface over USB serial to operate the inputs, inject weights and faults, and read the device state. | Planned | [Verification plan](VERIFICATION_PLAN.md), section 4 |
-| SYS-10 | The image shown on the display shall be readable by automated tests, over USB serial in the test build and over SWD in any build. | Planned | [Verification plan](VERIFICATION_PLAN.md), section 5 |
-| SYS-11 | Release builds shall not include the test command interface. | Planned | [Verification plan](VERIFICATION_PLAN.md), section 4 |
+| SYS-09 | A test build shall provide a command interface over USB serial to operate the inputs, inject weights and faults, and read the device state. | Implemented | `CORE/test_cli`, `APP/test_cli`. [Verification plan](VERIFICATION_PLAN.md), section 4 |
+| SYS-10 | The image shown on the display shall be readable by automated tests, over USB serial in the test build and over SWD in any build. | Implemented | `CORE/hmi/display_recorder.rs`. [Verification plan](VERIFICATION_PLAN.md), section 5 |
+| SYS-11 | Release builds shall not include the test command interface. | Implemented | Checked in CI by `cargo xtask test-code`. [Verification plan](VERIFICATION_PLAN.md), ST-4 |
 | SYS-12 | A firmware release shall be published only if CI accepts a report showing that the on-target tests passed on the files being released. | Planned | [Verification plan](VERIFICATION_PLAN.md), section 8 |
 
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
index fc84396..217dcf9 100644
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -3,6 +3,6 @@
 How the firmware, host tools and web page are verified against [REQUIREMENTS.md](REQUIREMENTS.md).
 
-- **Status:** partly built. The off-device layers run in CI, except for the checks listed under "Starting point". The
-  on-target rig, its tests and the release gate are not built yet.
+- **Status:** partly built. The off-device layers run in CI. The test image is built too. The on-target rig, its tests
+  and the release gate are not built yet.
 - **Off device:** four layers of automated tests that run in CI on every pull request.
 - **On target:** automated tests on a real coaster, connected by SWD and USB. A person starts them, and they produce a
@@ -67,10 +67,9 @@ Three decisions shape the plan:
 ### Starting point
 
-- CI builds the bootloader, application, command-line tool and web page, and runs the L0 static checks except ST-4.
+- CI builds the bootloader, application, test image, command-line tool and web page, and runs all the L0 static checks.
   The `unit and component` job runs all the unit tests (section 3.2) and component tests (section 3.3). It also
   compares every screen in section 3.4 with its reference image, and runs XFR. The `system` job runs SIM and CLI, and the
   `web` job runs WEB.
-- T1 to T6 (section 2) are done. Of T7, the commands themselves are done, and run in the simulated coaster. The USB
-  serial device is not. All the application logic is in `smartcoaster-core`, and the bootloader's download loop
+- T1 to T7 (section 2) are done. All the application logic is in `smartcoaster-core`, and the bootloader's download loop
   is in `smartcoaster-bootloader-core`.
 - Those two crates, `smartcoaster-messages`, `smartcoaster-host-core` and `smartcoaster-shared-utils` build and run tests
@@ -121,6 +120,6 @@ settings can be faked without further change.
 | ST-1 | `cargo fmt --check` and `cargo clippy` for host and `thumbv6m-none-eabi` | Any difference, or any warning not in the crate's list of allowed existing findings (`[lints.clippy]` in its `Cargo.toml`) |
 | ST-2 | Build bootloader, application (release and `test-cli`), command-line tool on three systems, and WASM | A build fails |
-| ST-3 | Section sizes from the ELF files | Bootloader exceeds 64 KB less 256 bytes, application exceeds 2 MB, or static RAM grows more than 10% without the baseline being updated |
-| ST-4 | The release image contains no test command code | A `test_cli` symbol is found |
+| ST-3 | Section sizes from the ELF files | Bootloader exceeds 64 KB less 256 bytes, application exceeds 2 MB, or static RAM grows more than 10% without the baseline being updated. The test image is not measured, but does not link if it exceeds 2 MB |
+| ST-4 | The release bootloader and application contain no test command code | The text `test_cli` is anywhere in the ELF file, which holds the names of all modules, also of code that was merged into other functions. It also fails if the names were removed from the file, or if the test image does not have the text, because the check would then prove nothing |
 | ST-5 | `cargo deny` | A dependency has a known vulnerability, an incompatible licence, or comes from an unapproved source. Unsound, unmaintained and yanked dependencies are reported but do not fail |
 | ST-6 | Requirement coverage: `cargo xtask coverage` | An Implemented or Partial requirement has no test, or the tables in section 9 are wrong |
@@ -218,6 +217,16 @@ A text interface over USB serial, compiled only with the `test-cli` feature.
   The host uses the product name to tell the two apart.
 - **Test image only:** the release application still does not start the USB peripheral.
+- **Building it:** `cargo xtask build test-image`. It is the application with the feature `test-cli`, in a build profile of
+  its own, `test-image`. The profile has the same settings as a release but its own folder, so one image cannot take the
+  place of the other.
 - **Runs in:** the high-priority executor, for both the USB device task and the command task, so it still answers when the
-  display or storage task is busy or stuck.
+  display or storage task is busy or stuck. If the storage does not answer within 0.5 s, `status` gives `layout=-`.
+  Commands that read or write settings or the history have to wait for the storage.
+- **Nobody reading:** if the computer does not collect a packet within 0.5 s, the coaster drops the rest of that reply. It
+  is then ready for the next request.
+- **With other USB features:** a feature that needs USB in the application (NVM-10, NVM-11) adds its own serial port or
+  other interface to the same USB device. In the test image, the port for test commands comes last, so that a feature has
+  the same interface numbers in both images. The test program takes the last serial port of the device called
+  `SmartCoaster Test`. Until such a feature exists, it is the only one.
 - **Not available:** before the computer has recognised the USB device, after a panic, or while the debug probe has halted
   the processor. Tests use SWD at those times.
@@ -250,5 +259,7 @@ a CRC-16 of the line, up to the space before the `*`. It is CRC-16/IBM-3740, in
   is carried out again, because its reply can be too long to store. USB does not lose characters while interrupts are off
   for a flash erase, but replies are delayed, and one can be lost if the connection drops.
-- The serial port disappears when the coaster restarts. For `reset`, the coaster sends its final line before restarting.
+- The serial port disappears when the coaster restarts. For `reset`, the coaster sends its final line, takes itself
+  off the USB bus and then restarts. Restarting the processor alone does not take it off the bus. After a reset by the
+  debug probe, the port therefore stays until the application starts again, but does not answer.
   The host never repeats `reset`: it treats the port closing as success, waits for the port to return, with a time limit,
   and starts a new sequence.
@@ -274,5 +285,5 @@ a CRC-16 of the line, up to the space before the `*`. It is CRC-16/IBM-3740, in
 | `led get` | The last 12 colours sent to the LEDs |
 | `tasks` | Time since each task last ran, and messages waiting in each channel |
-| `mem` | Heap used and peak, and peak stack use. The simulated coaster cannot measure its stack |
+| `mem` | Heap used, peak and size, and stack peak and size. The simulated coaster cannot measure its stack |
 | `reset` | Restart the coaster |
 
@@ -284,6 +295,7 @@ Interrupts, the debouncer and the encoder decoder are all tested. Using the phys
 - **Encoder:** each step changes both lines, and the knob can rest with both contacts closed. Pulling a line low then
   does nothing, and driving it high would short the RP2040's output to ground. The command therefore overrides the level
-  that the chip reads from the pin, and the one that its interrupt sees. The pin voltage does not change, and the
-  physical knob has no effect until the command lets go.
+  that the chip reads from the pin, and the one that its interrupt sees. The pin voltage does not change. The command lets
+  go at its end if the lines are then as the knob itself has them, which is after an even number of steps in all. Until
+  then, the physical knob has no effect.
 
 **How weights are injected.** The replacement is at `AsyncStrainGaugeInterface`, the lowest software level above the
@@ -495,9 +507,9 @@ flowchart LR
 | Job | Contents | Runs on | Time target |
 |---|---|---|---|
-| `static` | ST-1, ST-4 to ST-6 | Every pull request, push to `main` and tag | 5 min |
+| `static` | ST-1, ST-5 and ST-6 | Every pull request, push to `main` and tag | 5 min |
 | `unit and component` | UT, CT, UI, XFR | Same | 5 min |
 | `system` | SIM, CLI | Same | 10 min |
 | `web` | WEB | Same | 5 min |
-| `build` | ST-2, then ST-3 on the files it built; stores the release files and the test image | Same | As today |
+| `build` | ST-2, then ST-3 and ST-4 on the files it built; stores the release files and the test image | Same | As today |
 | `release` | Creates the draft, as today, and adds `SHA256SUMS` covering the release files and the test image | `v*` tag, after all the jobs above | 1 min |
 | `publish` | Checks the on-target report, then publishes the draft | Started by hand for a tag | 2 min |
@@ -715,4 +727,7 @@ the pull request that builds it.
 | SYS-06 | - | Shown by the release workflow running |
 | SYS-08 | UT-CALC | - |
+| SYS-09 | SIM-CLI, ST-2 | HT-04, HT-08, HT-16, HT-17 |
+| SYS-10 | SIM-CLI | HT-07, RT-03 |
+| SYS-11 | ST-4 | - |
 
 ## 10. What automation does not cover
````

## Amendment: forget the last request when the port closes

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |

### Context

The coaster remembers the last request that changed something, and its final line. If the same line arrives again, it
repeats the final line and does nothing. A host can then safely send a request again when the reply was lost.

It also remembers across programs. If one program ends with `1 btn click`, and the next one starts with `1 btn click`, the
second gets the old `ok`, and the button is not pressed. A test could then pass or fail for the wrong reason.

### Decision

The test image forgets the last request when a program opens or closes the port. This is the same moment at which it
already removes an unfinished request, so both use one signal. That signal comes when the computer changes the control
lines or the speed of the port, and when it resets the USB bus.

```mermaid
sequenceDiagram
    participant A as First program
    participant C as Coaster
    participant B as Next program
    A->>C: 1 btn click
    C-->>A: 1 ok (button pressed)
    A->>C: 1 btn click (sent again)
    C-->>A: 1 ok (nothing done)
    A->>C: closes the port
    Note over C: Forgets the last request
    B->>C: 1 btn click
    C-->>B: 1 ok (button pressed)
```

The simulated coaster does not change. Its port has no control lines, so it cannot see a program open or close it.

There is no change to what users see. The format of requests and replies is the same.

### Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Hosts must use fresh sequence numbers | No change to the coaster | Every program and every person who types commands must know the rule. Breaking it gives a wrong `ok`, not an error |
| Forget after a time | Also works in the simulated coaster | A slow host could have a request carried out twice. A quick next program would still get the old reply |

### Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The connection drops after a request was carried out, and the host sends it again after it opens the port again. It is then carried out twice | Unlikely, moderate | The plan tells the host not to do this. It starts a new sequence, and reads the state if it needs to know |
| A program changes the speed or control lines between a request and its repeat | Unlikely, minor | The same. Programs set these when they open the port |
| A test passes in the simulated coaster and behaves differently on a real one | Unlikely, minor | The plan names the difference. A program that starts with `version` works the same on both |

### Verification

Written first, and seen to fail, as part of SIM-CLI (SYS-09), with the real command code and a fake port:

- The same request from the next program is carried out again.
- The same request twice from one program is still carried out once.

On a coaster: the same two cases, with the button and the encoder.

### Change to the verification plan

Section 4.1. Applied after approval.

```diff
   arrives twice, the coaster repeats the final line and does not carry out the command again. A command that only reads
   is carried out again, because its reply can be too long to store. USB does not lose characters while interrupts are off
   for a flash erase, but replies are delayed, and one can be lost if the connection drops.
+- The test image forgets the last request, and any unfinished one, when a program opens or closes the port. The next
+  program can therefore use the same sequence numbers. A host must not send a request again after it has opened the port
+  again, because the coaster could carry it out twice. It starts a new sequence. The simulated coaster cannot see its port
+  open or close, so there a program starts with a command that only reads, such as `version`.
 - The serial port disappears when the coaster restarts. For `reset`, the coaster sends its final line, takes itself
```
