# DR-0015: Run the whole application in a simulated coaster

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Requirements** | No status changes. SYS-09 and SYS-10 stay Planned, because the test image for a real coaster is not built yet |
| **Related** | Verification plan, sections 3.5 and 4, tests SIM-DAY, SIM-SET, SIM-CAL, SIM-ERR and SIM-SOAK. Builds on [DR-0004](DR-0004-usb-test-interface.md), [DR-0010](DR-0010-display-recorder-and-golden-images.md), [DR-0012](DR-0012-drink-monitor-and-application-component-tests.md) and [DR-0014](DR-0014-weighing-storage-led-input-clock-component-tests.md). Issues [#7](https://github.com/paulhampson/smart-coaster-fw/issues/7), [#8](https://github.com/paulhampson/smart-coaster-fw/issues/8), [#11](https://github.com/paulhampson/smart-coaster-fw/issues/11), [#12](https://github.com/paulhampson/smart-coaster-fw/issues/12), [#14](https://github.com/paulhampson/smart-coaster-fw/issues/14) and [#54](https://github.com/paulhampson/smart-coaster-fw/issues/54). New open item OI-0013 |

## Context

Every task of the application is tested by itself, with its neighbours faked. Nothing tests them together, so a fault
that needs two or more of them is found only by using a coaster. The verification plan answers this with a simulated
coaster, and five system tests that control it.

What limits the choice:

- No coaster is available for this work.
- The same tests should later run on a real coaster, so the commands must suit both.
- What the coaster does must stay the same, including its known bugs. Fixing those is separate work.
- The settings store can be set up only once in a program, so a restart needs a new process.
- Released firmware wraps round when a number overflows. A normal computer test build panics instead (OI-0008, OI-0009).

A throwaway trial of this design was built and run on a computer. The figures below come from it.

## Decision

Add `smartcoaster-sim`, a program that runs every application task from `smartcoaster-core` with fake hardware. Tests
control it through a pseudo-terminal, with the commands in section 4 of the verification plan. The commands go in
`smartcoaster-core`, so that the test image for a real coaster can use the same code.

```mermaid
flowchart LR
    subgraph test["Test program"]
        t["SIM tests"] --> c["Coaster<br/>sends commands,<br/>checks replies"]
    end
    subgraph sim["smartcoaster-sim process"]
        cli["test_cli<br/>in smartcoaster-core"]
        tasks["All application tasks<br/>and their channels<br/>real"]
        fake["Fake pins, scale, clock chip,<br/>LED ring, display and flash"]
        cli -- "input, weight, faults" --> fake
        fake <--> tasks
        tasks -- "status, screen, log" --> cli
    end
    c <-- "pseudo-terminal" --> cli
    fake <-- "flash and clock,<br/>kept over a restart" --> files[("Files")]
```

**1. Commands.** The new `test_cli` module of `smartcoaster-core` has all the commands in section 4.2 of the plan. It is
compiled only with the feature `test-cli`, which the application crate does not turn on. What differs between coasters is
behind a small trait: pulling an input line low, reading the LEDs and memory, and restarting.

Some details were still open. They are set out in the plan changes below: the kind of CRC, the reply to a repeated
request, the names of the settings, and how long a click or a turn takes.

**2. Simulated coaster.**

| Part | How it works |
|---|---|
| Tasks | Started and connected as in the application's `main.rs`. The one with the highest priority runs first, but a task is never interrupted while it runs |
| Time | Moves in steps of 1 ms, and only while a command runs. The same test gives the same result on any computer |
| Scale | 10 readings per second. The commands replace its readings above the HX711 driver |
| Flash | The real sizes, in memory. A write to flash that was not erased is refused |
| Heap | The tasks get their own 16 KB, as on the coaster, so that a leak or a full heap is seen |
| Restart | `reset` saves the flash and the clock to files, and starts the program again |
| Build | A new `sim` build profile: optimised, and numbers wrap round as in a release |

**3. System tests.** They are in `smartcoaster-sim/tests` and run in the `system` job.

| Test | What it does |
|---|---|
| SIM-DAY | 12 drinks and 3 refills from 08:00. Each hour it compares the total, rates, target and log with values that the test works out, and the screen with a reference image. After midnight, a new drink starts a new total |
| SIM-SET | Changes each setting through the menu, restarts, and checks that it is kept and used |
| SIM-CAL | Calibrates through the screens with a noisy scale. A 250 g load must read within 1 g, also after a restart |
| SIM-ERR | A scale fault and a clock fault, each while monitoring, in settings and while calibrating |
| SIM-SOAK | Random drinks, turns, presses and menu visits, with a fixed starting number. After each, the coaster must still notice a vessel. Heap use must return to its starting level |
| SIM-CLI | A new one: every command, and damaged, repeated and wrong requests |

**4. SIM-SOAK is shared between four coasters.** One coaster takes about 30 s to simulate a day, so 30 days would take
about 15 minutes. The target for the whole job is 10 minutes. Four coasters with different random input therefore
run side by side for 8 days each: 32 days in all. In the trial this took 4 min 40 s on 4 processors.

**5. Known bugs.** Two limits keep SIM-SOAK clear of bugs that stop the coaster. OI-0013 records them, so that they are
removed with the bugs.

- **#7:** each menu visit is short, and ends soon after a monitoring setting changes. It does not calibrate.
- **#11:** the encoder turns at 10 steps per second.

Where a test checks correct behaviour that a known bug breaks, that check is in its own test, marked as an expected
failure. A bug that a component test already marks is marked again only if the system test adds something. #7 is marked
once more here, for the case below. SIM-DAY takes its first drink after midnight a few minutes late, because of #54, and
does not check the screen before it, because of #12. SIM-SET checks the display timeout outside monitoring, because
of #8.

**6. What the trial found about #7.** It happens much sooner than the 2 to 3 minutes that the issue gives. Changing
"Target type" three times fills the queue at once. About 19 encoder steps later, all input is ignored until a restart.
Moving loads while calibrating also fills the queue. **Approving this record includes adding this as a comment on #7.**

## Why this option

- It tests the real tasks, channels, storage and screens together, with only the hardware replaced.
- Tests use only what a person could do or see, plus the commands. They can later run on a real coaster.
- Days of use take minutes, and every failure can be repeated exactly.
- It adds no dependency. Every crate it uses is already in the workspace.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | Faults between tasks are found only by users |
| Run all tasks inside the test program, with no serial port | Less code, a little faster | The tests could not run on a real coaster, the commands would stay untested, and a restart needs a new process anyway |
| Emulate the RP2040 | Tests the real binary and its drivers | No emulator is known to cover the whole board, and it would run far slower. The on-target tests cover this |
| Use the `embassy` executor for `std` | Less code | It does not follow the priorities, and does not say when all tasks are waiting, which is when the clock may move |
| Put the commands in `smartcoaster-sim` only | The core stays smaller | The real test image would need a second copy, which could differ |
| One coaster for 30 days | Finds a fault that needs more than 8 days in one run | About 15 minutes for each pull request. A fault that slow is unlikely: the log is full after half a day |
| Run SIM-SOAK only at night or before a release | Faster pull requests | A fault would be found after it is merged |

## Consequences

- The `system` job gets longer: about 5 minutes for the tests, plus the build. A first build took
  5 minutes in the trial, mostly for the icon crate. Later runs use the cache. A run without the cache can therefore
  pass the 10-minute target.
- A change to how `main.rs` connects the tasks must also be made in `smartcoaster-sim`.
- The remaining part of T7 is the USB serial device, its task and the pin override.
- No change to the released firmware, stored data or the bootloader. `smartcoaster-core` gets one optional
  dependency, `crc`, which the messages crate already uses.

## Benefits

- Every pull request is tested with more than 30 days of simulated use.
- Fixes for bugs between tasks, such as #7, can be proved without a coaster.
- The commands are tested before the first real coaster uses them.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The wiring in the simulator differs from `main.rs`, so a fault there is missed | Possible, moderate | The architecture document says to keep the two in step. The on-target tests use the real `main.rs` |
| Tasks are never interrupted, so a fault that needs an interruption at one exact moment is missed | Likely, moderate | The record does not claim this. HT-18 tests it on a coaster |
| Sizes differ on a 64-bit computer. Heap use is higher than on the coaster, and stack use is not measured | Certain, minor | SIM-SOAK looks for growth, not for an exact size. HT-18 measures both on a coaster |
| SIM-SOAK avoids #7 and #11, so it can hide another fault in the same place | Possible, moderate | OI-0013 |
| The soak test makes the job too slow on GitHub's computers, which may be slower than the one used here | Possible, minor | The first run in CI shows it. The number of days is one constant, but less than 30 in all needs approval |
| Command code gets into a release | Unlikely, serious | The feature is off unless asked for, and the application does not ask for it. Check ST-4 is added with the test image |

## Verification

The tests for the commands (SIM-CLI) are written first and seen to fail. The application code exists already, so a
SIM test cannot fail first for lack of it. Instead, each behaviour is broken on purpose, to see that a test fails for the
expected reason.

| Test | Requirements |
|---|---|
| SIM-DAY | MON-04, MON-05, NVM-03 |
| SIM-SET | TGT-01, TGT-03, DSP-08, DSP-10, SET-04, SET-06, SET-07, NVM-01 |
| SIM-CAL | WGH-02, WGH-04 |
| SIM-ERR | WGH-05 |
| SIM-SOAK | DSP-02 |

Also checked: all other tests, format, lint, `cargo deny`, both firmware builds and the size check. The commands are also
built for the RP2040, because the test image will need that.

**Not tested:** nothing is run on a coaster. The commands have not been used over USB. Interrupts, real timing, flash wear,
stack use and the drivers are outside the simulator.

## Changes to grounding documents

Applied after approval. REQUIREMENTS.md does not change.

````diff
diff --git a/AGENTS.md b/AGENTS.md
--- a/AGENTS.md
+++ b/AGENTS.md
@@ -128,2 +128,3 @@ Dependencies already in use when this rule was added have not been reviewed.
 | Test the command-line tool | `cargo test -p firmware-loader-cli`, on Linux |
+| Test the whole application in a simulated coaster | `cargo test --profile sim -p smartcoaster-sim`, on Linux. The soak test takes about 5 minutes. To leave it out, add `-- --skip soak` |
 | Test the web page | `cargo xtask wasm --release` and `cargo build -p smartcoaster-bootloader-sim`. Then, in `web-interface-tests`, `npm ci`, `npx playwright-core install chromium-headless-shell` and `npm test` |
diff --git a/docs/ARCHITECTURE.md b/docs/ARCHITECTURE.md
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ -131,3 +131,4 @@ flowchart TD
     tm["smartcoaster-test-macros<br/>requirement tags on tests"]
-    sim["smartcoaster-bootloader-sim<br/>simulated coaster in update mode, for tests"]
+    blsim["smartcoaster-bootloader-sim<br/>simulated coaster in update mode, for tests"]
+    appsim["smartcoaster-sim<br/>simulated coaster that runs the application, for tests"]
 
@@ -140,3 +141,4 @@ flowchart TD
     blcore --> msgs
-    sim --> blcore
+    blsim --> blcore
+    appsim --> appcore
     core --> msgs
@@ -160,2 +162,6 @@ without a coaster.
 
+`smartcoaster-sim` runs every task of the application on a computer, with a fake scale, clock chip, LED ring, display and
+flash. Tests control it through a serial port, with the commands in section 4 of the
+[verification plan](VERIFICATION_PLAN.md). It connects the tasks as `APP/main.rs` does, so keep the two in step.
+
 ### 3.2 Application modules
@@ -173,2 +179,3 @@ The modules are in `smartcoaster-core`. The last column shows what the applicati
 | `storage` | Flash access, settings and the consumption log. | The flash device `NV_STORAGE`, and where the log is in flash |
+| `test_cli` | The commands that system tests use. Compiled only with the `test-cli` feature, which no released image has. | Nothing yet |
 
@@ -1052,3 +1059,4 @@ The application records its version, git commit and tag at build time with the `
   bootloader's download loop and the host session. The command-line tool, and the web page in a browser, are run against
-  a simulated coaster in update mode. The application and bootloader crates have no automated tests of their own yet.
+  a simulated coaster in update mode. The whole application is run in another simulated coaster, for days of simulated
+  use. The application and bootloader crates have no automated tests of their own yet.
   [VERIFICATION_PLAN.md](VERIFICATION_PLAN.md) describes the full plan.
diff --git a/docs/OPEN_ITEMS.md b/docs/OPEN_ITEMS.md
--- a/docs/OPEN_ITEMS.md
+++ b/docs/OPEN_ITEMS.md
@@ -21 +21,2 @@ IDs always increase and are never reused. Closed items stay in the table.
 | OI-0012 | A flash write or erase turns interrupts off. If that happens while a scale reading is being clocked out, the clock line could stay high for more than 60 µs, which resets the HX711 and gives one wrong reading. Check on a coaster whether this happens, and whether it is ever taken as a vessel being moved. | Open | 2026-12-30 | | |
+| OI-0013 | SIM-SOAK keeps each visit to the menu short, makes at most about two monitoring changes in it, and never calibrates, because of [#7](https://github.com/paulhampson/smart-coaster-fw/issues/7). It also turns the encoder at 10 steps per second, because of [#11](https://github.com/paulhampson/smart-coaster-fw/issues/11). Remove each limit when its bug is fixed. | Open | 2026-12-30 | | |
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -4,3 +4,4 @@ How the firmware, host tools and web page are verified against [REQUIREMENTS.md]
 
-- **Status:** a plan. The test suites, command interface and display capture described here are not built yet.
+- **Status:** partly built. The off-device layers run in CI, except for the checks listed under "Starting point". The
+  on-target rig, its tests and the release gate are not built yet.
 - **Off device:** four layers of automated tests that run in CI on every pull request.
@@ -69,5 +70,6 @@ Three decisions shape the plan:
   ST-6. The `unit and component` job runs all the unit tests (section 3.2) and component tests (section 3.3). It also
-  compares every screen in section 3.4 with its reference image, and runs XFR. The `system` job runs CLI, and the `web`
-  job runs WEB.
-- T1 to T6 (section 2) are done. All the application logic is in `smartcoaster-core`, and the bootloader's download loop
+  compares every screen in section 3.4 with its reference image, and runs XFR. The `system` job runs SIM and CLI, and the
+  `web` job runs WEB.
+- T1 to T6 (section 2) are done. Of T7, the commands themselves are done, and run in the simulated coaster. The USB
+  serial device is not. All the application logic is in `smartcoaster-core`, and the bootloader's download loop
   is in `smartcoaster-bootloader-core`.
@@ -184,2 +186,8 @@ extra command, `sim advance <seconds>`, moves its clock.
 
+- **Time stands still between commands.** The clock moves only during `sim advance`, and in commands that take time, such
+  as `btn click`. A test therefore gives the same result on a fast or a slow computer.
+- **Optimised build:** it is built with the `sim` profile, which is quick to run. As in a release, numbers that overflow
+  wrap round.
+- **Restart:** `reset` starts the program again. Only the flash and the clock chip keep their contents.
+
 | ID | Scenario |
@@ -189,4 +197,5 @@ extra command, `sim advance <seconds>`, moves its clock.
 | SIM-CAL | Calibrate through the screens, then check a known mass |
-| SIM-ERR | Scale and clock faults while monitoring, in settings and while calibrating; input must keep working |
-| SIM-SOAK | 30 simulated days of random but repeatable input; no panic, no stall, no heap growth |
+| SIM-ERR | Scale and clock faults while monitoring, in settings and while calibrating; input must keep working. After a failed calibration it stops until a restart, until WGH-06 is built |
+| SIM-SOAK | At least 30 simulated days of random but repeatable input, shared between four coasters that run side by side; no panic, no stall, no heap growth |
+| SIM-CLI | Every command in section 4.2; damaged, repeated and wrong requests |
 
@@ -220,3 +229,3 @@ A text interface over USB serial, compiled only with the `test-cli` feature.
 A request is `<sequence> <command>`. A reply is any number of data lines, then one final line. Each reply line ends with
-a CRC-16 of the line.
+a CRC-16 of the line, up to the space before the `*`. It is CRC-16/IBM-3740, in four hexadecimal digits.
 
@@ -226,3 +235,5 @@ a CRC-16 of the line.
 > 18 status
-< 18 : state=Monitoring substate=VesselPlaced total=250 rate=125 *91C4
+< 18 : state=Monitoring substate=VesselPlaced layout=1 *91C4
+< 18 : total=250.0 last-hour=125.0 day-rate=17.9 *5E02
+< 18 : mode=daily target=2000.0 target-rate=150.0 *A3D7
 < 18 ok *77B0
@@ -236,4 +247,5 @@ a CRC-16 of the line.
   final line before sending the next request.
-- If no final line arrives within 1 second, the host sends the same line again. The coaster repeats its stored reply to a
-  repeated sequence number and does not carry out the command twice. USB does not lose characters while interrupts are off
+- If no final line arrives within 1 second, the host sends the same line again. If the same request
+  arrives twice, the coaster repeats the final line and does not carry out the command again. A command that only reads
+  is carried out again, because its reply can be too long to store. USB does not lose characters while interrupts are off
   for a flash erase, but replies are delayed, and one can be lost if the connection drops.
@@ -251,4 +263,4 @@ a CRC-16 of the line.
 | `status` | Application state, monitoring state, total, rates, targets, active layout |
-| `btn press\|release\|click\|hold <ms>` | Drive the button input |
-| `enc <n>` | Turn the encoder `n` steps; negative is anticlockwise |
+| `btn press\|release\|click\|hold <ms>` | Drive the button input. A click lasts 50 ms |
+| `enc <n>` | Turn the encoder `n` steps, at 10 steps per second; negative is anticlockwise |
 | `weight real\|set <grams>\|raw <counts>\|noise <counts>` | Use the real scale, or replace its raw readings |
@@ -256,3 +268,3 @@ a CRC-16 of the line.
 | `rtc get\|set <ISO date-time>` | Read or set the clock chip |
-| `setting get\|set <name> [value]` | Read or write a stored setting |
+| `setting get\|set <name> [value]` | Read or write a stored setting: `led-brightness`, `display-brightness`, `display-timeout`, `layout`, `target-type`, `target-daily`, `target-hourly`, `target-time`, `tare`, `gradient` or `noise-bits` |
 | `log count\|dump <n>\|clear` | Inspect or clear the consumption history |
@@ -263,3 +275,3 @@ a CRC-16 of the line.
 | `tasks` | Time since each task last ran, and messages waiting in each channel |
-| `mem` | Heap used and peak, and peak stack use |
+| `mem` | Heap used and peak, and peak stack use. The simulated coaster cannot measure its stack |
 | `reset` | Restart the coaster |
@@ -273,3 +285,3 @@ the physical knob at the same time does no harm.
 HX711 driver. Filtering, calibration and drink detection therefore run as normal. `weight set` converts grams to counts
-with the stored calibration.
+with the stored calibration, and is refused if there is none.
 
````
