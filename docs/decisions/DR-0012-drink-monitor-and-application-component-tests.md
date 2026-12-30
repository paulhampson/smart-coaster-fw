# DR-0012: Test the drink monitor and the application manager as whole tasks

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Requirements** | MON-02 and WGH-02 become Partial, because of two faults found. MON-05 stays Partial, with one more fault noted |
| **Related** | Verification plan, tests CT-MON and CT-APP. Follows [DR-0007](DR-0007-unit-tests-in-ci.md), [DR-0008](DR-0008-hardware-traits.md) and [DR-0009](DR-0009-drink-calculations.md). Issues [#7](https://github.com/paulhampson/smart-coaster-fw/issues/7), [#12](https://github.com/paulhampson/smart-coaster-fw/issues/12) and [#14](https://github.com/paulhampson/smart-coaster-fw/issues/14), and three new ones: [#53](https://github.com/paulhampson/smart-coaster-fw/issues/53), [#54](https://github.com/paulhampson/smart-coaster-fw/issues/54), [#55](https://github.com/paulhampson/smart-coaster-fw/issues/55) |

## Context

The drink monitor decides what counts as a drink. The application manager decides which screen is active and passes
messages between the other tasks. Their worst known bugs, #7 and #14, are queues that fill up after minutes of use. Unit
tests cannot show that.

Part of CT-MON exists, in five test programs. The application manager has no tests.

What limits the choice:

- No coaster is available for this work.
- What the coaster does must stay the same, including its known bugs. Fixing those is separate work.
- Channels and stores are shared through `static`s, so one test can affect the next in the same program. Today each such
  program holds one test.

## Decision

Complete CT-MON and CT-APP in `smartcoaster-core/tests`. They run the real tasks with a virtual clock, a fake scale, fake
neighbours and the flash model. No firmware code changes, and no dependency is added.

```mermaid
flowchart LR
    scale["Fake scale"] --> dm["DrinkMonitoring<br/>real"]
    dm <--> st["Real log store<br/>on RAM flash"]
    dm -- "DRINK_MONITOR_CHANNEL" --> am["ApplicationManager<br/>real"]
    am -- "APP_CHANNEL" --> dm
    ui["Fake input<br/>and screens"] --> am
    am --> rec["Test reads<br/>every message"]
```

Most tests run one of the two tasks. The 30-minute settings test runs both, joined by their real channels.

**1. Tests**

| Suite | Cases |
|---|---|
| CT-MON | Changes just under and over 10 g; a weight that will not settle; several drinks and refills; midnight with the vessel on and off; target type changed while running; restart; a reader that takes one message every 500 ms; flash writes that fail; scale errors |
| CT-APP | Start-up; every transition in section 7.2 of the architecture document; every input in every state; settings requests; clearing the history; calibration, with a failure at each step; test mode and its 2 s hold; drink updates in every state; 30 minutes in settings |

**2. Clean start.** Each test first empties the stores and channels it uses, and tests in one program take turns. One
program can then hold many tests. The verification plan asks for `cargo nextest` instead, so its rule changes.

**3. Flash model.** The existing one gains a switch that makes writes fail. Stopping part-way through an operation belongs
with the storage tests (CT-STO), and is not added here.

**4. Known bugs.** The tests check the correct behaviour and are marked as expected failures, as section 8.3 of the
verification plan says.

| Issue | Marked test |
|---|---|
| #7 | Drink updates are read in every state. After 30 minutes in settings, with a drink part-way, the total is right and input still works |
| #12 | Already marked: the total is sent as 0 at midnight |
| #14 | After a scale error, application messages are still read |

**#14 is narrower than its issue says.** The drink monitor stops for good only if the scale fails while it waits for a
stable weight. At other times it keeps trying. Each error message comes back to it through the application manager and makes
it try again, so it repeats the error about 4 times a second. If the scale recovers, monitoring carries on. The architecture
document says that it always stops, so it needs a correction.

**5. New faults.** Three were found while preparing this. Each was reproduced on a computer, not on a coaster. They are not
fixed here. **Approving this record included creating a GitHub issue for each, and adding a comment to #14 with the
correction above.** Each gets a marked test.

| | Fault | What the user sees |
|---|---|---|
| [#53](https://github.com/paulhampson/smart-coaster-fw/issues/53) | A weight change is missed if any message reaches the drink monitor before its next reading, up to about 250 ms later. The message makes it start comparing again from the new weight | Lifting the vessel while turning the encoder is not noticed. Putting it back 150 g lighter then shows "removed", and the drink is not counted until the next time it is placed. A refill before that loses it |
| [#54](https://github.com/paulhampson/smart-coaster-fw/issues/54) | A drink placed after midnight, but before the next 60 s update, is added to the old day's total, which is then set to 0 | The first drink of the day is left out of the total. A restart brings it back, because it is in the history |
| [#55](https://github.com/paulhampson/smart-coaster-fw/issues/55) | A button press while calibration shows "Please wait" is kept, and used as the answer to "Put 500g on device" | Calibration measures with no mass on the coaster and reports that it is complete. Weights are then wrong ([#40](https://github.com/paulhampson/smart-coaster-fw/issues/40)) |

## Why this option

- It finds faults that depend on time and on several messages, in milliseconds.
- One program with many tests builds faster than many programs. A first build and run of the existing ones took 5 minutes.
- It works with plain `cargo test`, which CI and the instructions for this repository already use.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | #7 and #14 could return unnoticed after a fix, and the new faults stay unknown |
| Add `cargo nextest`, as the plan says | Each test gets its own process, so nothing can leak | One more tool for CI and every developer to install. Plain `cargo test` would then give false failures. It can still be added later |
| Keep to one test in each program | Nothing can leak, no change to the plan | About 25 more programs, each linked separately, or long tests in which one failure hides the rest |
| Give each task its own stores instead of `static`s | No shared state at all | Changes the firmware. Not needed for these tests |
| Fix the bugs at the same time | Fewer marked tests | Each fix changes what the user sees and needs its own decision |

## Consequences

- CT-MON and CT-APP run in the existing `unit and component` job on every pull request.
- Fixing one of the marked bugs also means removing its mark.
- No change to the firmware, stored data or the bootloader.

## Benefits

- Every application state and transition is covered.
- Fixes for #7, #12, #14 and the three new faults can be checked without a coaster.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| State leaks from one test to the next | Unlikely, moderate | The clean start is shared code. The tests are also run one at a time, and in random order several times, before this is finished |
| A fake behaves differently from the real neighbour | Possible, moderate | The fakes use the real channels, with their real sizes. The simulated coaster and the tests on a coaster come later |
| A marked test fails for the wrong reason | Unlikely, moderate | Only the check for the bug has the issue number in its message. A trial fix is used to see that the mark must then be removed |

## Verification

The code under test exists, so a new test cannot fail first because of missing code. Instead, each behaviour is broken on
purpose, to see that a test fails for the expected reason. Tests for bugs fail on today's code, and are then marked.

| Suite | Requirements |
|---|---|
| CT-MON | MON-01 to MON-05, MON-07 to MON-09, TGT-01, TGT-05, NVM-03, WGH-05 |
| CT-APP | WGH-02, WGH-05, MON-09, DSP-02, DSP-10, SET-02, SET-09, SET-10, SYS-02 |

Also checked: all other tests, format, lint, `cargo deny`, both firmware builds and the size check.

**Not tested:** nothing is run on a coaster.

## Changes to grounding documents

Applied after approval, with the numbers of the new issues. SET-05 loses CT-APP, because the menu decides which item is
first, and UI-MENU already checks it.

````diff
diff --git a/docs/ARCHITECTURE.md b/docs/ARCHITECTURE.md
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ -642,3 +642,3 @@ sequenceDiagram
 - `WEIGHT_CHANNEL` is a broadcast, so the drink monitor also sees a `RequestFailed` caused by calibration. It treats
-  this as a scale error and stops.
+  this as a scale error (section 7.5).
 
@@ -659,3 +659,3 @@ stateDiagram-v2
     VesselRemoved --> Error: scale error
-    Error --> [*]: restart needed
+    Error --> [*]: restart needed, see below
 ```
@@ -664,2 +664,10 @@ A weight is stable when four readings in a row are within 5 g.
 
+The error message asks the user to restart the coaster. What the drink monitor does until then depends on when the scale
+failed:
+
+- **While it waited for a stable weight:** it stops for good, and no longer reads its messages
+  ([#14](https://github.com/paulhampson/smart-coaster-fw/issues/14)).
+- **At any other time:** each message it gets makes it try the scale again. If the scale still fails, it sends the error
+  again. If the scale works, monitoring carries on, but the screen shows the error until the vessel is next moved.
+
 ```mermaid
@@ -1024,4 +1032,5 @@ The application records its version, git commit and tag at build time with the `
 - **Testing:** CI runs unit tests for `smartcoaster-core`, the messages, the host session and the shared drawing helpers.
-  It also compares every screen, including those of the bootloader, with a reference image, and runs whole firmware
-  transfers between the bootloader's download loop and the host session. The application and bootloader crates have no
+  It runs the drink monitor and the application manager as whole tasks with a virtual clock. It also compares every
+  screen, including those of the bootloader, with a reference image, and runs whole firmware transfers between the
+  bootloader's download loop and the host session. The application and bootloader crates have no
   automated tests of their own yet. [VERIFICATION_PLAN.md](VERIFICATION_PLAN.md) describes the full plan.
diff --git a/docs/REQUIREMENTS.md b/docs/REQUIREMENTS.md
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
@@ -22,3 +22,3 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 | WGH-01 | The device shall measure the weight on the coaster in grams at least 4 times per second. | Implemented | `CORE/application/weighing_manager.rs` |
-| WGH-02 | The user shall be able to calibrate the scale through on-screen steps: empty the coaster, then place a 500 g mass. | Implemented | `CORE/application/application_manager.rs` |
+| WGH-02 | The user shall be able to calibrate the scale through on-screen steps: empty the coaster, then place a 500 g mass. | Partial | `CORE/application/application_manager.rs`. A button press during "Please wait" is taken as "the mass is in place". See [#55](https://github.com/paulhampson/smart-coaster-fw/issues/55). |
 | WGH-03 | Calibration shall measure the sensor noise and discard that many low-order bits from later readings. | Partial | `CORE/weight/weight.rs`. Readings with almost no noise give a wrong number of bits. See [#41](https://github.com/paulhampson/smart-coaster-fw/issues/41). |
@@ -35,6 +35,6 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 | MON-01 | After power-up the device shall wait for a weight change of more than 10 g before showing monitoring data. | Implemented | `CORE/drink_monitor/drink_monitoring.rs` |
-| MON-02 | The device shall treat a stable weight change of more than 10 g as a vessel being placed or removed. A weight is stable when 4 consecutive readings are within 5 g. | Implemented | `drink_monitoring.rs` |
+| MON-02 | The device shall treat a stable weight change of more than 10 g as a vessel being placed or removed. A weight is stable when 4 consecutive readings are within 5 g. | Partial | `drink_monitoring.rs`. A change that happens at the same moment as a button press, a turn or another message can be missed. See [#53](https://github.com/paulhampson/smart-coaster-fw/issues/53). |
 | MON-03 | When a vessel is placed, the device shall count the weight lost since the last placement as consumption, at 1 g = 1 ml. | Implemented | `drink_monitoring.rs` |
 | MON-04 | A weight gain between placements shall be treated as a refill and not change consumption. | Implemented | `drink_monitoring.rs` |
-| MON-05 | The device shall keep a total for the current day and reset it at midnight. | Partial | The total resets, but the display keeps showing the old one until the next drink. See [#12](https://github.com/paulhampson/smart-coaster-fw/issues/12). |
+| MON-05 | The device shall keep a total for the current day and reset it at midnight. | Partial | The total resets, but the display keeps showing the old one until the next drink. See [#12](https://github.com/paulhampson/smart-coaster-fw/issues/12). A drink in the first minute after midnight can be left out of the new total. See [#54](https://github.com/paulhampson/smart-coaster-fw/issues/54). |
 | MON-06 | The device shall calculate the day's average rate (ml/hour since midnight), using at least 1 hour as the divisor. | Implemented | `drink_monitoring.rs` |
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -68,4 +68,4 @@ Three decisions shape the plan:
 - CI builds the bootloader, application, command-line tool and web page, and runs the L0 static checks except ST-4 and
-  ST-6. The `unit and component` job runs all the unit tests (section 3.2), and parts of CT-HMI, CT-RTC, CT-LED, CT-STO
-  and CT-MON. It also compares every screen in section 3.4 with its reference image, and runs XFR.
+  ST-6. The `unit and component` job runs all the unit tests (section 3.2), CT-MON and CT-APP, and parts of CT-HMI, CT-RTC,
+  CT-LED and CT-STO. It also compares every screen in section 3.4 with its reference image, and runs XFR.
 - T1 to T6 (section 2) are done. All the application logic is in `smartcoaster-core`, and the bootloader's download loop
@@ -104,5 +104,5 @@ settings can be faked without further change.
   60-second timer in about 2 ms.
-- **One process per test:** the application's channels and stores are `static`. Run tests with `cargo nextest`, which
-  starts a process for each test, so no state leaks between them. Until `cargo nextest` is added, each test program in
-  `tests/` that uses a `static` holds one test, because `cargo test` starts a process for each program.
+- **Clean start for each test:** the application's channels and stores are `static`. A test program in `tests/` that uses
+  them holds one test, because `cargo test` starts a process for each program. It may hold more if every test in it first
+  empties the stores and channels it uses, and the tests take turns.
 - **Flash model:** a RAM-backed `NorFlash` with the real page and sector sizes. It rejects writes to flash that has not
@@ -547,3 +547,3 @@ the pull request that builds it.
 | WGH-04 | CT-STO, SIM-CAL | HT-03 |
-| WGH-05 | CT-WGH, CT-APP, SIM-ERR | HT-16 |
+| WGH-05 | CT-WGH, CT-MON, CT-APP, SIM-ERR | HT-16 |
 
@@ -597,3 +597,3 @@ the pull request that builds it.
 | SET-04 | UI-MENU, SIM-SET | HT-09 |
-| SET-05 | UI-MENU, CT-APP | HT-09 |
+| SET-05 | UI-MENU | HT-09 |
 | SET-06 | UT-SET, SIM-SET | HT-10 |
````
