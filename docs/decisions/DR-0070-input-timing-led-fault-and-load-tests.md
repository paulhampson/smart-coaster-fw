# DR-0070: Test input, timing, LEDs, scale faults and load on a real coaster

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2027-01-02 |
| **Approved by** | Paul Hampson, 2027-01-02 |
| **Requirements** | SET-01, SET-07, DSP-02, DSP-10, DSP-17, DSP-18, MON-09, LED-01 to LED-03, WGH-05, NVM-05, NVM-08, SYS-01, SYS-04 and SYS-09. No status changes |
| **Related** | Extends [DR-0054](DR-0054-on-target-test-program.md) and [DR-0065](DR-0065-scale-calibration-and-drink-cycle-tests.md). The LED fault below is [#155](https://github.com/paulhampson/smart-coaster-fw/issues/155). No new dependencies |

## Context

The on-target test program checks start-up, the scale, calibration and a drink cycle. The verification plan describes six
more tests that show how the coaster behaves in use: input (HT-08), monitoring during settings (HT-13), display timeout
(HT-14), LEDs (HT-15), a scale fault (HT-16) and load (HT-18).

Most of this depends on real timing, so the simulated coaster cannot prove it. Two things are missing:

- **Nothing tells the computer how often the LEDs are updated.** `led get` gives only the last colours.
- **`log count` cannot be used for the log read in HT-15.** It reads the history in the high-priority tasks, which also
  drive the LEDs. The firmware itself never does that.

### What a trial on the test coaster showed

Throwaway versions of the six tests ran on 2027-01-01 and 2027-01-02. A reset by the debug probe stood in for a power
cut, and test commands stood in for a hand.

| Test | Result |
|---|---|
| HT-08 | No step or press was lost, also at the fastest speed. First version: 60 of 800 steps took 201 to 204 ms. Last version, twice: at most 82 ms for a step and 75 ms for a press |
| HT-13 | Passed. 48 drinks, 6,480 ml in all, each counted to within 1 ml |
| HT-14 | Passed. Dark 300.2 to 300.3 s after the last input. On again 126 ms after a press, 127 ms after a step and 1,184 ms after the vessel was lifted |
| HT-15 | All colours that were checked were right. 240 updates per second and none late, alone and during 260 reads of the log by the storage task. The calibration and About patterns were not checked. Each run as a whole failed, because of an extra part that sent `log count` (see below) |
| HT-16 | Passed twice. The warning icon and the error log were not checked |
| HT-18 | No verdict yet. The one run was stopped 9 s before its 15 minutes were over. Until then every task ran, with a longest idle time of 1,098 ms, and the log had no errors. The heap, the stack and the input times were not read at the end |

**About the two results of HT-08.** Two things changed between the versions, so the trial does not show which one
mattered:

- The first version read a whole screen every 40 ms. The last one looks for a new frame about every 5 ms.
- The last version also ran with a changed interrupt priority, described below. This record does not include that change.

The final code will therefore be measured again. If a step takes more than 200 ms, that is a real failure of DSP-18 and
will be reported. The limit will not be changed.

### A fault that the trial found

Sending `log count` again and again **stopped the LEDs until the next restart**. Later the application task stopped too.
The likely cause is a race in `embassy-rp` 0.8.0:

- The interrupt handler for finished DMA transfers wakes the waiting task first, and clears its flag last.
- It has a lower priority than the executor of the LED task. So the LED task can interrupt it, and finish one more
  transfer before the flag is cleared. That transfer's signal is then lost, and the LED task waits for ever.

With the same priority for both, the LEDs recovered after each of three such rounds. That was one run, so it supports the
cause but does not prove it.

The release firmware has the same priorities. It has no `log count`, and the fault has not been seen there. **The
correction is not part of this record.** It changes the released firmware, so it needs an issue and a record of its own.

## Decision

Add the six tests to the on-target tests, with two new commands in the test image. The released firmware does not change.

| Test | What it does |
|---|---|
| **HT-08** Input | On the monitoring screen, each of five turns must show the next layout. In test mode: 200 steps each way at 10 per second, then 100 presses at 5 per second. The time runs from before the command is sent until the count on the screen has changed, so the measured time is never too short. Then 200 steps each way at 50 per second, and 100 clicks without a pause. The counts on the screen must be exact |
| **HT-13** Monitoring during settings | Stays in the menu for 10 minutes. About every 12 s a drink is injected, and the total must rise by it, to within 1 ml. After each drink the encoder moves to the next item, which must match its reference image |
| **HT-14** Display timeout | See below |
| **HT-15** LEDs | See below |
| **HT-16** Scale fault | Places a vessel, then turns the fault on. The error screen must match its reference image, all LEDs must pulse red, and `errors` must list the failure. The menu must open and turn. After the fault ends, monitoring goes on. The warning icon stays until the vessel is lifted and placed again |
| **HT-18** Load | For 15 minutes, in cycles of about 5 s: a weight change, a saved setting, a visit to the menu and another layout |

**HT-14 in detail.** With a timeout of 5 minutes, this happens three times, with a different input each time:

```mermaid
flowchart LR
    a["Last input"] --> b["Display goes off<br/>after 300 s ± 5 s"] --> c["Stays off<br/>for 5 s"] --> d["Press, step<br/>or lift"] --> e["Display is on.<br/>Same state<br/>and layout"]
```

Only the lift may change the state, to "vessel removed".

**HT-15 in detail.** LED brightness is at its highest, so that one step is a small part of the colour.

| Part | Checks |
|---|---|
| Thresholds | With an hourly target and nothing drunk: 50 ml/hour behind is green, 51 is amber, 200 is amber and 201 is red. Red turns at least twice as fast |
| Other states | Menu, the three steps of calibration, test mode and About each show the pattern in the UI specification |
| Colours | The test works out the colours itself from the UI specification and the light curve of [DR-0055](DR-0055-smoother-leds-at-low-brightness.md). Each part of a colour may be one step off |
| Rate | In each second of 20 s of monitoring, then of 60 s in which the log is read again and again: 216 to 264 updates |

The history is filled with about 200 records first, by changing a target, which adds a record each time.

**HT-18 in detail.**

| Check | Limit |
|---|---|
| Tasks, in every cycle | Each has run in the last 5 s. Some run only after an input, and there is one in every cycle |
| Input to screen, in every cycle | 500 ms |
| Total, after every drink | Within 1 ml |
| Heap | The lowest of 20 readings at the end is not above the highest of 20 at the start, both on the same screen |
| Stack | The peak is at most 75% of its size |

`mem` is also read once a minute, so that the evidence of a run that was cut short still shows the trend.

**Midnight.** The total starts again at midnight. HT-13 and HT-18 do not compare the total for a drink within two
minutes of it, and go on with the rest.

**New commands,** only in the test image:

| Command | What it gives |
|---|---|
| `led frames` | How many times the LEDs were updated since start-up, when the last time was, and how many updates came more than 10 ms after the one before. They are due every 4.2 ms |
| `log read` | The number of records, after reading the whole history in the executor of the storage task |

```text
> 31 led frames
< 31 : number=14780 ms=61792 late=0 *....
< 31 ok *....
> 32 log read
< 32 : 208 *....
< 32 ok *....
```

## User interface

Coaster users will see no difference. No screen and no LED pattern changes. Developers see six more tests. Now,
`cargo xtask on-target --list` gives HT-01 to HT-04 and the RT tests. These lines are added:

```text
HT-08 Input (SET-01, DSP-02, DSP-18, SYS-09)
HT-13 Monitoring during settings (MON-09)
HT-14 Display timeout (DSP-10, SET-07)
HT-15 LEDs (LED-01, LED-02, LED-03, SYS-01, SYS-04, NVM-05)
HT-16 Scale fault (WGH-05, DSP-17, LED-02, NVM-08, SYS-09)
HT-18 Load (SYS-04, NVM-05)
```

A run adds these lines. **The figures are examples, not results:**

```text
HT-08 Input: passed in 103.9 s
  400 encoder steps: on the screen within 82 ms, half of them within 36 ms
  100 presses: on the screen within 74 ms, half of them within 40 ms
  fast: 200 of 200 steps clockwise, 200 of 200 anticlockwise and 100 of 100 presses counted
HT-13 Monitoring during settings: passed in 610.7 s
  48 drinks, 6480 ml in all, each counted to within 1 ml
HT-14 Display timeout: passed in 928.5 s
  blank 300.3, 300.2, 300.2 s after the last input
  on again 126 ms after a press, 127 ms after a step and 1184 ms after the vessel was lifted
HT-15 LEDs: passed in 180.5 s
  monitoring: 240 to 240 updates per second, 0 of them late
  reading the log: 240 to 240 updates per second, 0 of them late, 260 reads of the log
HT-16 Scale fault: passed in 30.0 s
HT-18 Load: passed in 925.0 s
  180 cycles, 90 drinks: input on the screen within 140 ms, longest idle time of a task 1098 ms
  heap 2716 bytes before and 2716 after, stack peak 9380 of 223520 bytes
```

A failure is shown as before, with the measured values after it:

```text
HT-08 Input: FAILED in 109.1 s
  1 of 400 encoder steps took longer than 200 ms to reach the screen
  400 encoder steps: on the screen within 201 ms, half of them within 82 ms
```

## Why this option

- Each test checks what a user would notice: lost input, a wrong total, a dark display, wrong lights or a stopped
  coaster.
- The limits come from the requirements and the verification plan. None was widened to fit the trial.
- `log read` uses the log in the same way as the firmware does, so HT-15 tests the firmware and not the test command.
- Nobody has to press, look or answer, so the tests can run at night.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | Timing, LEDs and long use stay untested on a coaster |
| Correct the LED fault here too | HT-15 could also cover it | It changes the released firmware, and deserves a test and a decision of its own |
| Use `log count` in HT-15 | No new command | It stops the LEDs in a way that released firmware has not shown |
| Measure the LED rate by sending `led get` often | No new command | The replies are much slower than 240 per second |
| Time an input from the reply to its command | Shorter times | The reply comes after the input has ended, so the time would be too short |
| Watch the display and LEDs with a camera | Shows what a person sees | Times and exact colours cannot be taken from it, and other test rigs may have none |
| Set the clock before HT-13 and HT-18, to keep away from midnight | The total is always compared | The clock must be put right afterwards, also after a failure. At most one or two drinks are left out |
| Make HT-13, HT-14 and HT-18 shorter | Saves about 30 minutes | The plan asks for these times, and slow faults need them |

## Consequences

- **A full run takes about 46 minutes longer.** HT-13, HT-14 and HT-18 are 41 minutes of it. With the tests that wait in
  other pull requests, it is about 80 minutes. The plan's target is 90.
- CI runs the six tests on the simulated coaster, whose clock can be moved on. The time this adds will be measured and
  reported.
- The test image gets slightly larger. The release `.bin` files stay the same, byte for byte.
- HT-16 leaves one entry in the error log of the test coaster.
- Coasters in use, stored data and the update protocol do not change.

## Benefits

- The time limit for input, the LED rate and the display timeout are measured on the real processor.
- Long use is tested before each release, with the heap, stack and every task watched.
- The trial alone found a fault that can stop the LEDs.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| HT-08 fails with the final code, because the interrupt priority was what made the difference | Possible. It would be a real fault | Report it, and correct the cause in a change of its own |
| The LED fault happens in a test and stops it | Unlikely with `log read`. It would be a real fault | The task and LED checks show it. It is not hidden or retried |
| No test covers the LED fault until it is corrected | Certain, moderate | It gets its own issue, and the correction its own test |
| The computer is slow, and an input seems to take longer than it did | Possible, minor | The time can only be too long, never too short. The report shows the largest and the middle time |
| `Scale reading failed` is expected in HT-16, so a real scale fault in that test is not reported | Unlikely, minor | HT-02 checks the real scale |
| A full run becomes too long to start often | Likely, minor | `--only` runs one test |

## Verification

Tests come first, and are seen to fail:

| Test | What it shows |
|---|---|
| Component tests of the LED record | The number, time and late updates are right, just below and just above 10 ms |
| SIM-CLI, extended | `led frames` and `log read`, and wrong arguments |
| Tests of the checks, on made-up values | Each limit fails just beyond it and passes just within it: input time, LED rate, colours, idle time, heap, stack and timeout |
| SIM-OT | The six tests pass on the simulated coaster |
| Faults put in on purpose, in throwaway builds | Each of the six tests fails for a fault of its own, such as a lost step or a wrong threshold |

On the test coaster, with the final build: all tests, and HT-08, HT-15 and HT-16 more than once.

Also: all other tests, format, lint, all firmware builds, size and coverage checks, and a byte comparison of the release
`.bin` files with those of `main`.

**Will not be tested:** a hand on the knob or the button, and a real vessel. That the panel goes dark and the LEDs light
up, because the tests see only what was sent. Real loss of power. A full history during the log read of HT-15. Other
coasters.

## Changes to grounding documents

Applied after approval. REQUIREMENTS.md, ARCHITECTURE.md and UI_SPECIFICATION.md do not change. The list of tests in the
first lines may differ by then, if other tests are merged first.

````diff
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
index 8f55a8b..47ddfaa 100644
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -3,8 +3,8 @@
 How the firmware, host tools and web page are verified against [REQUIREMENTS.md](REQUIREMENTS.md).
 
 - **Status:** partly built. The off-device layers run in CI. The test image and the on-target test program are built too,
-  with the on-target tests HT-01 to HT-04, RT-01, RT-02, RT-03 and RT-09. The other on-target tests, the report and the
-  release gate are not built yet.
+  with the on-target tests HT-01 to HT-04, HT-08, HT-13 to HT-16, HT-18, RT-01, RT-02, RT-03 and RT-09. The other
+  on-target tests, the report and the release gate are not built yet.
 - **Off device:** four layers of automated tests that run in CI on every pull request.
 - **On target:** automated tests on a real coaster, connected by SWD and USB. A person starts them, and they produce a
   test report. A firmware release is published only if a CI check accepts that report.
@@ -290,11 +290,13 @@ a CRC-16 of the line, up to the space before the `*`. It is CRC-16/IBM-3740, in
 | `rtc get\|set <ISO date-time>` | Read or set the clock chip |
 | `setting get\|set <name> [value]` | Read or write a stored setting: `led-brightness`, `display-brightness`, `display-timeout`, `layout`, `empty-limit`, `target-type`, `target-daily`, `target-hourly`, `target-time`, `tare`, `gradient` or `noise-bits` |
 | `log count\|dump <n>\|clear` | Inspect or clear the consumption history |
+| `log read` | Read the whole history in the executor of the storage task, as the firmware itself does, and give the number of records. `log count` reads it in the high-priority tasks, and holds up the LEDs |
 | `errors` | List the entries of the error log, the newest first |
 | `log fill <n>` | Write `n` generated records, to test a full log quickly |
 | `display info` | Frame number, display on or off, contrast |
 | `display dump` | Send the current frame (section 5) |
 | `led get` | The last 12 colours sent to the LEDs |
+| `led frames` | How many times the LEDs were updated since start-up, when the last time was, and how many updates came more than 10 ms after the one before |
 | `tasks` | Time since each task last ran, and messages waiting in each channel |
 | `mem` | Heap used, peak and size, and stack peak and size. The simulated coaster cannot measure its stack |
 | `panic` | Make the firmware panic, to check that a test then fails. There is no reply |
@@ -500,17 +502,17 @@ fails the test, even if its own checks pass.
 | HT-05 | Rates and targets | Day average, last-hour figure and both target types match values calculated by the test |
 | HT-06 | Midnight | Clock set to 23:59:50; the total resets and the screen shows it within 60 s |
 | HT-07 | Monitoring layouts | Each of the five layouts matches its reference image; the choice survives a reset |
-| HT-08 | Input | 200 encoder steps in each direction and 100 presses, at normal and fast speeds: none lost at normal speed, no panic at any speed, and each step at normal speed is on the screen within 200 ms |
+| HT-08 | Input | In test mode, 200 encoder steps in each direction and 100 presses, one at a time at 10 steps and 5 presses per second, then as fast as the commands allow: all are counted at both speeds, no panic, and each one at normal speed is on the screen within 200 ms. Each turn on the monitoring screen shows the next layout |
 | HT-09 | Menu | Every item is reached with the encoder and matches its reference image |
 | HT-10 | Settings | Every setting is changed through the screens, takes effect, and survives a reset |
 | HT-11 | Date and time | Setting them through the screens changes the clock chip; time keeps running across a reset |
 | HT-12 | History | Fill the log past its limit; the oldest records go, the rest read back; clearing asks first and defaults to "No" |
-| HT-13 | Monitoring during settings | 10 minutes in the menu with drinks injected; totals are right and input still works |
-| HT-14 | Display timeout | With a 5-minute timeout the monitoring screen blanks at 5 minutes ± 5 s, and wakes on input, which does nothing else, and when a vessel is lifted |
-| HT-15 | LEDs | The colours sent match the state and thresholds, to within one step; 240 ± 24 updates per second, including during a 60-second log read |
-| HT-16 | Scale fault | The error screen and LED pattern appear, and input still works |
+| HT-13 | Monitoring during settings | 10 minutes in the menu with a drink about every 12 s: the total is right to within 1 ml after each, and the encoder still moves through the menu, which matches its reference images |
+| HT-14 | Display timeout | With a 5-minute timeout the monitoring screen blanks at 5 minutes ± 5 s and stays dark for 5 s. A press, an encoder step and lifting the vessel each turn it on again. The press and the step do nothing else |
+| HT-15 | LEDs | The colours sent match the state to within one step: on both sides of each threshold, in the menu, in calibration, in test mode and on the About screen. Red moves faster than green and amber. 240 ± 24 updates per second in every second, also while the history is read again and again for 60 s by `log read` |
+| HT-16 | Scale fault | The error screen, its entry in the error log and the red LED pulse appear. The menu still opens and turns. When the scale works again, monitoring goes on. The warning icon stays until a vessel is next placed |
 | HT-17 | Test mode, About and heap screens | Values match `status`, `version` and `mem`; a 2 s hold leaves test mode |
-| HT-18 | Load | 15 minutes of combined drinks, menu use and log writes: every task keeps running, input reaches the screen within 500 ms, heap returns to its starting level, and stack has at least 25% spare |
+| HT-18 | Load | 15 minutes of combined drinks, menu use, layout changes and saved settings: every task has run in the last 5 s at each check, input reaches the screen within 500 ms, the total is right, heap returns to its starting level, and stack has at least 25% spare |
 
 ### 7.2 Release image and bootloader
 
````
