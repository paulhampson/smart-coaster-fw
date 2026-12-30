# DR-0014: Test the weighing, storage, LED, input and clock tasks

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Requirements** | SET-01 becomes Partial, because of two faults found. WGH-05 stays Partial, with two more faults noted |
| **Related** | Verification plan, tests CT-WGH, CT-STO, CT-LED, CT-HMI and CT-RTC. Follows [DR-0012](DR-0012-drink-monitor-and-application-component-tests.md). Issues [#15](https://github.com/paulhampson/smart-coaster-fw/issues/15), [#16](https://github.com/paulhampson/smart-coaster-fw/issues/16), [#40](https://github.com/paulhampson/smart-coaster-fw/issues/40) and [#41](https://github.com/paulhampson/smart-coaster-fw/issues/41). Four new ones: [#57](https://github.com/paulhampson/smart-coaster-fw/issues/57), [#58](https://github.com/paulhampson/smart-coaster-fw/issues/58), [#59](https://github.com/paulhampson/smart-coaster-fw/issues/59) and [#60](https://github.com/paulhampson/smart-coaster-fw/issues/60). New open item OI-0012 |

## Context

The verification plan has seven component test suites. Two are done: the drink monitor and the application manager. In
the other five, these parts are missing:

| Suite | Tested today | Missing |
|---|---|---|
| CT-WGH | Scale calculations; one HX711 reading | The weighing task, its rate, its replies, and recovery from an error |
| CT-STO | Restart; log that wraps | Power loss; a full log of the real size; failing writes; settings that are saved for years |
| CT-LED | Each pattern | The LED task: which state or rate gives which pattern, and the frame rate |
| CT-HMI | Clean and bouncing presses; both directions | Fast turning; long press; bouncing turns; button and encoder used together |
| CT-RTC | Set, read, read failure | A clock that fails at start-up; two changes in one second |

What limits the choice:

- No coaster is available for this work.
- What the coaster does must stay the same, including its known bugs. Fixing those is separate work.
- The settings store is a `static` that can be set up only once in a program.

## Decision

Complete the five suites in `smartcoaster-core/tests`, with the shared clock, flash model and clean start that DR-0012
uses. No firmware code changes, and no dependency is added.

```mermaid
flowchart LR
    chip["Fake HX711 chip<br/>on two pins"] --> w["Driver, scale and<br/>weighing task<br/>real"] --> wc["Real channels"]
    pins["Fake button and<br/>encoder pins"] --> i["Input task<br/>real"] --> ic["Real channel"]
    msg["Real channels"] --> l["LED task and<br/>controller<br/>real"] --> ring["Fake LED ring"]
    rtc["Fake clock chip"] <--> r["Clock task<br/>real"]
    st["Settings and log<br/>storage<br/>real"] <--> ram["Flash model with<br/>power loss"]
```

**1. Tests**

| Suite | Cases to add |
|---|---|
| CT-WGH | At least 4 readings a second; tare, calibrate, then weigh; the reply to each request; a failure at each step; recovery after errors; a scale that stops answering |
| CT-STO | Power lost at every step of writing to the log, starting a new sector, clearing the log, and saving a setting; a full 32 KB log; reading the last hour from it; changing LED brightness during that read; 3,000 saves of one setting; writes that fail |
| CT-LED | Pattern for every state and calibration step; colour and speed just inside and outside each limit; the final hour; brightness while running; 30 frames a second, also when many messages arrive |
| CT-HMI | Bouncing turns; 100 steps a second; a 2 s hold; a press or release just before a turn; a spike on an encoder line |
| CT-RTC | A clock that fails at start-up; the later of two changes in one second is used; every subscriber gets each second |

**2. Fake HX711.** The chip in the HX711 tests gives one reading. It moves to `tests/common`, and gives a new one every
100 ms, with some noise. Its pins can fail, or stop answering.

**3. Flash model.** It gains a power switch that turns off after a chosen number of steps. A written byte is one step.
Erasing a sector is two, so it can stop half-way. A test repeats an operation with the power lost one step later each
time, until it completes. After each, it restarts the storage and checks that:

- everything stored before is still there. A full log may lose its oldest sector, as it does without a power loss
- the interrupted item is either complete or absent
- new items can be stored.

**4. Known bugs.** The tests check the correct behaviour and are marked as expected failures, as section 8.3 of the
verification plan says. #40 and #41 already have marked tests.

| Issue | Marked test |
|---|---|
| #15 | A scale error while monitoring gives the red pulse |
| #16 | The LEDs show progress within 1 s of leaving settings |

**5. New faults.** Four were found while preparing this. Each was reproduced on a computer, not on a coaster. What the
user sees comes from reading the code. They are not fixed here. **Approving this record included creating a GitHub issue
for each.** Each gets a marked test.

| | Fault | What the user sees |
|---|---|---|
| [#57](https://github.com/paulhampson/smart-coaster-fw/issues/57) | If the HX711 stops answering, the driver waits for ever. The only errors it can report are pin errors, and the RP2040's pins cannot fail. So no scale error can be reported on a coaster today | With a broken or unplugged scale, no error message. Monitoring stops noticing the vessel, and calibration stays on "Please wait" |
| [#58](https://github.com/paulhampson/smart-coaster-fw/issues/58) | A press or release is lost if the encoder starts to move within 4 ms of it. The encoder message cancels the wait for the button to settle | A press while turning does nothing. After a lost release, the next press does nothing |
| [#59](https://github.com/paulhampson/smart-coaster-fw/issues/59) | The encoder reports a step at the first edge on either line, before that line settles | A 1 ms spike, or turning part of a step and back, moves the selection by one |
| [#60](https://github.com/paulhampson/smart-coaster-fw/issues/60) | Scale messages wait until the application manager next uses the scale. An old reading error among them is taken as the answer to a new request | Calibration fails at once, although the scale works again. This cannot happen on a coaster until #57 is fixed |

#57 means that #14 and #15 cannot happen on a coaster today either. They matter once it is fixed, so they still need their
tests.

**6. Corrections to documents.** Two figures in the UI specification do not match the code:

- The LEDs pulse 2.5 times a second, not 3. The pattern takes 12 frames, not 10.
- Encoder steps are counted up to about 100 a second. In faster turns, steps are missed.

## Why this option

- It finds faults that depend on timing, and on power loss at one exact moment. A coaster cannot be made to do that
  reliably.
- The five suites share one clock, one flash model and one way of starting, so there is less test code to keep.
- It needs no new tool. CI already runs every test in this crate.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | Data loss on power failure, and four new faults, stay unproven |
| Test power loss only on a coaster (HT-18, RT-08) | Real flash | Hits only a few random moments. Still planned, because it shows what the model cannot |
| Use the flash model inside `sequential-storage` | Already written, and counts wear | It is private to that crate, and does not use the coaster's sizes |
| Lose power only between whole flash operations | Simpler | Misses half-written entries and half-erased sectors, which are the hard cases |
| Fix the faults at the same time | No marked tests | Each fix changes what the user sees and needs its own decision |

## Consequences

- All seven component suites run in the existing `unit and component` job on every pull request.
- Fixing one of the marked bugs also means removing its mark.
- No change to the firmware, stored data or the bootloader.

## Benefits

- A trial found no power loss that made stored data unreadable. The tests keep it that way.
- Fixes for #15, #16 and the four new faults can be checked without a coaster.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Real flash behaves differently from the model when power is lost. Bits can be left half-programmed, and an erase does not go from one end to the other | Likely, moderate | The record does not claim more than the model shows. The tests on a coaster stay in the plan |
| The fake HX711 hides a timing fault. For example, it does not reset if its clock stays high for 60 µs, as a real one does. A flash write turns interrupts off and could cause that | Possible, minor: one wrong reading | Added as OI-0012, to check on a coaster |
| State leaks from one test to the next | Unlikely, moderate | Same clean start as DR-0012. The tests are also run one at a time, and in random order several times |
| A marked test fails for the wrong reason | Unlikely, moderate | Only the check for the bug has the issue number in its message. A trial fix is used to see that the mark must then be removed |

## Verification

The code under test exists, so a new test cannot fail first because of missing code. Instead, each behaviour is broken
on purpose, to see that a test fails for the expected reason. Tests for bugs fail on today's code, and are then marked.

| Suite | Requirements |
|---|---|
| CT-WGH | WGH-01, WGH-03, WGH-05 |
| CT-STO | WGH-04, DSP-08, SET-10, MON-08, NVM-01, NVM-04, NVM-05 |
| CT-LED | LED-01, LED-02, LED-03, SET-08 |
| CT-HMI | SET-01 |
| CT-RTC | TIM-01, TIM-02 |

Also checked: all other tests, format, lint, `cargo deny`, both firmware builds and the size check.

**Not tested:** nothing is run on a coaster. For NVM-05, these tests show that the LED code does not wait for the log
read. Reading a setting does wait, but the LED and input tasks do that only at start-up, or never. That these tasks
really interrupt the read can be shown only on a coaster.

## Changes to grounding documents

Applied after approval, with the numbers of the new issues.

````diff
diff --git a/docs/ARCHITECTURE.md b/docs/ARCHITECTURE.md
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ -487,3 +487,3 @@ data:
 Each field after the timestamp starts with a one-byte type tag. Reading back uses only the timestamp and the last
-field. With at least one entry a minute, the log holds roughly 10-11 hours (*calculated*).
+field. A full log holds 596 to 680 entries, which is 9.9 to 11.3 hours at one entry a minute.
 
@@ -644,2 +644,9 @@ sequenceDiagram
 
+- The HX711 driver waits for a conversion with no time limit, so if the scale stops answering, neither a reading nor an
+  error is sent ([#57](https://github.com/paulhampson/smart-coaster-fw/issues/57)).
+  The driver reports only pin errors, and the pins of the RP2040 cannot fail, so the coaster cannot report a scale error
+  today.
+- Replies wait in `WEIGHT_CHANNEL` until they are read. A task that has not read for a while gets the last 10 first, and
+  takes an old error among them as the answer to a new request
+  ([#60](https://github.com/paulhampson/smart-coaster-fw/issues/60)).
 - Replies do not say which request they answer. This is safe only while one task at a time makes requests.
@@ -1041,3 +1048,4 @@ The application records its version, git commit and tag at build time with the `
 - **Testing:** CI runs unit tests for `smartcoaster-core`, the messages, the host session and the shared drawing helpers.
-  It runs the drink monitor and the application manager as whole tasks with a virtual clock. It also compares every
+  It runs each task of the application by itself with a virtual clock, and stops the storage part-way
+  through every flash write and erase. It also compares every
   screen, including those of the bootloader, with a reference image, and runs whole firmware transfers between the
diff --git a/docs/REQUIREMENTS.md b/docs/REQUIREMENTS.md
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
@@ -25,3 +25,3 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 | WGH-04 | Calibration values shall survive a power cycle. | Implemented | `CORE/weight/weight.rs` |
-| WGH-05 | The device shall show an error message if a scale reading or calibration fails. | Partial | Calibrating with no mass on the coaster is reported as done. See [#40](https://github.com/paulhampson/smart-coaster-fw/issues/40). |
+| WGH-05 | The device shall show an error message if a scale reading or calibration fails. | Partial | Calibrating with no mass on the coaster is reported as done. See [#40](https://github.com/paulhampson/smart-coaster-fw/issues/40). A scale that stops answering is not reported. See [#57](https://github.com/paulhampson/smart-coaster-fw/issues/57). An error from before calibration can make it fail. See [#60](https://github.com/paulhampson/smart-coaster-fw/issues/60). |
 | WGH-06 | The device shall recover from a scale error without a restart. | Planned | `TODO - error recovery?` in `drink_monitoring.rs`. Today the user must restart the device. |
@@ -89,3 +89,3 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 |---|---|---|---|
-| SET-01 | All functions shall be usable with one rotary encoder and its push button, with both debounced. | Implemented | `CORE/hmi/inputs.rs` |
+| SET-01 | All functions shall be usable with one rotary encoder and its push button, with both debounced. | Partial | `CORE/hmi/inputs.rs`. A press or release can be lost if the encoder moves within 4 ms of it. See [#58](https://github.com/paulhampson/smart-coaster-fw/issues/58). A spike, or part of a step, counts as a whole encoder step. See [#59](https://github.com/paulhampson/smart-coaster-fw/issues/59). |
 | SET-02 | Pressing the button on the monitoring screen shall open the settings menu. | Implemented | `monitoring/mod.rs` |
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -68,5 +68,5 @@ Three decisions shape the plan:
 - CI builds the bootloader, application, command-line tool and web page, and runs the L0 static checks except ST-4 and
-  ST-6. The `unit and component` job runs all the unit tests (section 3.2), CT-MON and CT-APP, and parts of CT-HMI, CT-RTC,
-  CT-LED and CT-STO. It also compares every screen in section 3.4 with its reference image, and runs XFR. The `system` job
-  runs CLI, and the `web` job runs WEB.
+  ST-6. The `unit and component` job runs all the unit tests (section 3.2) and component tests (section 3.3). It also
+  compares every screen in section 3.4 with its reference image, and runs XFR. The `system` job runs CLI, and the `web`
+  job runs WEB.
 - T1 to T6 (section 2) are done. All the application logic is in `smartcoaster-core`, and the bootloader's download loop
@@ -151,3 +151,3 @@ Each test runs one real task with fake neighbours and the virtual clock.
 | CT-MON | Drink monitor | Place, lift, drink, refill; changes just under and over 10 g; unstable readings; totals and last-hour figure restored after a restart; midnight while the vessel is on or off; target changes while running; every message it sends is also drained slowly, to show that a slow reader cannot stop it |
-| CT-WGH | Weighing manager, scale and HX711 driver | Reading rate; tare and calibrate; bit-level protocol against a scripted pin; read error, then recovery |
+| CT-WGH | Weighing manager, scale and HX711 driver | Reading rate; tare and calibrate; bit-level protocol against a scripted pin; read error, then recovery; scale that stops answering |
 | CT-STO | Settings and history storage | Survive a restart; log wraps and drops the oldest; 60-second read with a full log; power lost at every flash operation in turn, after which data must still be readable |
@@ -155,3 +155,3 @@ Each test runs one real task with fake neighbours and the virtual clock.
 | CT-LED | LED manager and controller | Pattern for each state; colour at each threshold; brightness; 30 frames per second |
-| CT-HMI | Debouncer and encoder | Clean and bouncing edges; both directions; fast turning; long press |
+| CT-HMI | Debouncer and encoder | Clean and bouncing edges; both directions; turning at up to 100 steps per second; long press; button and encoder used together |
 | CT-RTC | Clock task | Set, read, update once per second, read failure |
````
