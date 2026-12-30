# DR-0009: Split drink calculations from message handling, and complete the unit tests

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Requirements** | SYS-08 becomes Implemented. WGH-03 and WGH-05 become Partial, because of two faults found |
| **Related** | Verification plan, change T4 and tests UT-CALC, UT-WGH, UT-SET, UT-LOG. Follows [DR-0007](DR-0007-unit-tests-in-ci.md) and [DR-0008](DR-0008-hardware-traits.md). [Review of proptest](../dependency-review/proptest.md). Issues [#9](https://github.com/paulhampson/smart-coaster-fw/issues/9), [#12](https://github.com/paulhampson/smart-coaster-fw/issues/12), [#13](https://github.com/paulhampson/smart-coaster-fw/issues/13), [#17](https://github.com/paulhampson/smart-coaster-fw/issues/17), [#33](https://github.com/paulhampson/smart-coaster-fw/issues/33), and four new ones: [#40](https://github.com/paulhampson/smart-coaster-fw/issues/40), [#41](https://github.com/paulhampson/smart-coaster-fw/issues/41), [#42](https://github.com/paulhampson/smart-coaster-fw/issues/42), [#43](https://github.com/paulhampson/smart-coaster-fw/issues/43). OI-0001 |

## Context

The drink monitor works out rates, targets and the daily reset in the middle of code that sends messages and reads the
log. A test of one sum has to run the whole task, with a fake scale, flash and clock. SYS-08 asks for automated tests of
these calculations. The unit tests for weighing, settings and log records were also started, but not finished.

What limits the choice:

- No coaster is available for this work.
- What the coaster does must stay the same, including its known bugs. Fixing those is separate work.

## Decision

Move the calculations into a new module, `smartcoaster-core/src/drink_monitor/calculations.rs`, as plain functions. They
take numbers and times, and return a result. `DrinkMonitoring` keeps the state, the messages and the log, and calls them.
Then complete the four sets of unit tests.

```mermaid
flowchart LR
    in["Weights, log, clock,<br/>settings"] --> dm["DrinkMonitoring<br/>state and messages"]
    dm -- "numbers and times" --> calc["calculations<br/>plain functions"]
    calc -- "result" --> dm
    dm --> out["Updates and<br/>log entries"]
```

**1. The functions**

| Function | Result |
|---|---|
| `drink_volume(placed_before, placed_now)` | Weight lost between two placements, in ml. A refill gives 0 |
| `start_of_day(now)` | Midnight at the start of today |
| `last_hour_start(now)` | One hour ago. The log returns entries from that time on, including that exact time |
| `total_for_today(total, counted_from, now)` | The total, or 0 if `counted_from` is not the start of today |
| `day_average_rate(total, now)` | Total divided by the hours since midnight, using at least 1 hour |
| `hours_left(now, target_time)` | Hours until the target time, at least 1. Also 1 after the target time |
| `required_rate(daily_target, total, hours_left)` | What is left of the target for each hour, never below 0 |

The order of messages and calculations does not change. That order is part of #12, so the bug stays until it is fixed.

**2. Known bugs.** The tests check the correct behaviour and are marked as expected failures, as section 8.3 of the
verification plan says.

| Issue | Marked test |
|---|---|
| #9 | A newly chosen display timeout applies that number of minutes |
| #12 | At midnight the total is sent as 0, and the target rate starts from the full target |
| #13 | With no timeout stored, the display uses the default that the menu shows |
| #17 | With no target time stored, the whole target is not due at 10:00 |
| #33 | A damaged log record gives an error. Two tests are marked already. This adds the one way a log record can reach the bug |

**3. New faults.** Four were found while preparing this. **Approving this record included creating a GitHub issue
for each.** They are not fixed here.

| | Fault | Evidence | Marked test |
|---|---|---|---|
| [#40](https://github.com/paulhampson/smart-coaster-fw/issues/40) | Calibrating with no mass on the coaster is reported as done, and stores an infinite value. Every weight is then invalid until the scale is calibrated again | Run on a computer | Yes |
| [#41](https://github.com/paulhampson/smart-coaster-fw/issues/41) | If readings have almost no noise, such as from a scale that is stuck at one value, the number of bits to discard goes below zero. The released firmware stores a number such as 192, and then reads 0 g. **Calibrating again does not repair it**, because the number is never allowed to go down | Run on a computer, with and without overflow checks | Yes |
| [#42](https://github.com/paulhampson/smart-coaster-fw/issues/42) | A stored target type other than 0 or 1 stops the coaster each time it starts. No way to reach this in normal use is known | Run on a computer | Yes |
| [#43](https://github.com/paulhampson/smart-coaster-fw/issues/43) | A damaged history entry can stop the coaster, or stop drink monitoring without a message. No way to reach this in normal use is known, because stored items have a CRC | Reading the code | No. It belongs with the storage component tests (CT-STO) |

**4. Dependency.** `smartcoaster-core` gains `proptest` as a development dependency, at the version and features already
reviewed and in use. `Cargo.lock` gains no package. The firmware does not use it. The "Used by" line of its review gains
`smartcoaster-core`.

## Why this option

- Each rule can be checked at its limits with one line, and with many random values.
- The functions are short and have no state, so the move can be checked by reading.
- It is what the verification plan asks for.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No risk | SYS-08 stays unmet. Midnight and the target rules stay untested |
| Test only through the whole drink monitor | No change to the firmware | Slow to write and run, one test for each program, and a failure does not say which rule is wrong |
| One object that holds the day's state, with methods | Would keep the total and the date together, and make #12 easier to fix | The verification plan asks for plain functions. It also changes more code at once. It can be done when #12 is fixed |
| Fix the known bugs at the same time | Fewer marked tests | Each fix changes what the user sees and needs its own decision. #17 also needs an answer to OI-0001 |
| Move the last-hour sum into a function too | All sums in one place | It adds up entries as they arrive one at a time. A function for one addition would test nothing |

## Consequences

- The calculations can be tested, and later changed, without the rest of the drink monitor.
- The firmware binary changes, because code moves between functions.
- Fixing one of the marked bugs also means removing its mark.
- No change to stored data, messages, the bootloader or anything the user sees.

## Benefits

- SYS-08 is met: CI checks the calculations on every pull request.
- Midnight, hourly mode and missing settings gain their first tests.
- Faults #40 and #41, which a user could meet, are recorded.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A calculation changes by accident | Unlikely, serious | Tests of the whole drink monitor, including new ones for hourly mode and midnight, pass before and after the move. Flash and RAM size are compared |
| The tests fix behaviour that is still being questioned | Likely, minor | After the target time, 1 hour is used until midnight (OI-0001). The test says so, and changes if the answer does |
| The maths on the coaster differs from a computer | Very unlikely, minor | Both use the same 32-bit numbers. Only a test on a coaster can prove it |

## Verification

Tests of the whole drink monitor are written first and pass on today's code, except where marked. The tests of the
functions are then written and seen to fail, because the functions do not exist. Each new test is also seen to fail when
the behaviour it checks is broken on purpose.

| Tests | Requirements | Plan ID |
|---|---|---|
| Each function at its limits: under 1 hour since midnight; before, at and after the target time; target met; targets of 0 and 10,000 ml; midnight, month end, year end and 29 February | MON-03 to MON-07, TGT-04, SYS-08 | UT-CALC |
| Random values: the total never goes down within a day; the required rate over the hours left gives what remains; the average is never more than the total | MON-03, MON-06, TGT-04, SYS-08 | UT-CALC |
| Calibration with no mass; readings with almost no noise | WGH-03, WGH-05 | UT-WGH |
| Values between the menu options; missing and wrong stored values give the default | SET-06 to SET-08, TGT-01, TGT-03 | UT-SET |
| Every value of each type byte in a drink record, and random bytes, give a record or an error. The log format is the same as in release v0.3.0, which the existing tests of exact bytes cover | NVM-02 | UT-LOG |
| Whole drink monitor in hourly mode, and at midnight | MON-05, MON-06, TGT-06 | CT-MON, part |

They run in the existing `unit and component` job, so CI does not change. Also checked: format, lint for both targets,
`cargo deny`, both firmware builds and the size check.

**Not tested:** nothing is run on a coaster.

## Changes to grounding documents

Applied after approval. The plan speaks of a "documented default"
for each setting, but none was written down, so the architecture document gains today's defaults.

```diff
diff --git a/docs/ARCHITECTURE.md b/docs/ARCHITECTURE.md
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ -157,3 +157,3 @@ The modules are in `smartcoaster-core`. The last column shows what the applicati
 | `application` | `ApplicationManager` owns the application state. `LedManager` chooses LED patterns. `WeighingManager` runs the scale and answers requests. | - |
-| `drink_monitor` | Turns weight changes into consumption, rates and targets, and writes the consumption log. | - |
+| `drink_monitor` | Turns weight changes into consumption, rates and targets, and writes the consumption log. The sums are plain functions in `calculations`, which use no tasks, channels or clock. | - |
 | `hmi` | Encoder and button input, the display manager and all screens. | - |
@@ -445,15 +445,15 @@ own default.
 
-| Key | Setting | Type | Used by |
-|---|---|---|---|
-| 0 | `WeighingSystemTareOffset` | Float | Scale |
-| 1 | `WeighingSystemCalibrationGradient` | Float | Scale |
-| 2 | `SystemLedBrightness` | u8 | LEDs |
-| 3 | `SystemDisplayBrightness` | u8 | Display |
-| 4 | `WeighingSystemBitsToDiscard` | u8 | Scale |
-| 5 | `MonitoringTargetType` | u8 | Drink monitor |
-| 6 | `MonitoringTargetDaily` | u32, ml | Drink monitor |
-| 7 | `DisplayTimeoutMinutes` | u8 | Display |
-| 8 | `MonitoringDailyTargetTime` | Time | Drink monitor |
-| 9 | `MonitoringTargetHourly` | u32, ml | Drink monitor |
-| 10 | `MonitoringDisplayIndex` | u8 | Monitoring screen |
+| Key | Setting | Type | Used by | If missing |
+|---|---|---|---|---|
+| 0 | `WeighingSystemTareOffset` | Float | Scale | 0 |
+| 1 | `WeighingSystemCalibrationGradient` | Float | Scale | 0, so every weight reads as 0 until calibrated |
+| 2 | `SystemLedBrightness` | u8 | LEDs | 128 |
+| 3 | `SystemDisplayBrightness` | u8 | Display | 128 |
+| 4 | `WeighingSystemBitsToDiscard` | u8 | Scale | Measured at the first reading |
+| 5 | `MonitoringTargetType` | u8 | Drink monitor | 0, daily |
+| 6 | `MonitoringTargetDaily` | u32, ml | Drink monitor | 0 |
+| 7 | `DisplayTimeoutMinutes` | u8 | Display | 30 in the menu, but 15 is used ([#13](https://github.com/paulhampson/smart-coaster-fw/issues/13)) |
+| 8 | `MonitoringDailyTargetTime` | Time | Drink monitor | 00:00 ([#17](https://github.com/paulhampson/smart-coaster-fw/issues/17)) |
+| 9 | `MonitoringTargetHourly` | u32, ml | Drink monitor | 0 |
+| 10 | `MonitoringDisplayIndex` | u8 | Monitoring screen | 0, the first layout |
 
diff --git a/docs/REQUIREMENTS.md b/docs/REQUIREMENTS.md
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
@@ -23,5 +23,5 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 | WGH-02 | The user shall be able to calibrate the scale through on-screen steps: empty the coaster, then place a 500 g mass. | Implemented | `CORE/application/application_manager.rs` |
-| WGH-03 | Calibration shall measure the sensor noise and discard that many low-order bits from later readings. | Implemented | `CORE/weight/weight.rs` |
+| WGH-03 | Calibration shall measure the sensor noise and discard that many low-order bits from later readings. | Partial | `CORE/weight/weight.rs`. Readings with almost no noise give a wrong number of bits. See [#41](https://github.com/paulhampson/smart-coaster-fw/issues/41). |
 | WGH-04 | Calibration values shall survive a power cycle. | Implemented | `CORE/weight/weight.rs` |
-| WGH-05 | The device shall show an error message if a scale reading or calibration fails. | Implemented | `application_manager.rs`, `drink_monitoring.rs` |
+| WGH-05 | The device shall show an error message if a scale reading or calibration fails. | Partial | Calibrating with no mass on the coaster is reported as done. See [#40](https://github.com/paulhampson/smart-coaster-fw/issues/40). |
 | WGH-06 | The device shall recover from a scale error without a restart. | Planned | `TODO - error recovery?` in `drink_monitoring.rs`. Today the user must restart the device. |
@@ -185,3 +185,3 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 | SYS-07 | The menu library shall provide a builder that handles menus starting with a section heading. | Planned | `simple-embedded-graphics-menu/TODO.md`. A workaround is in place. |
-| SYS-08 | Consumption calculations shall have automated tests, run in CI. | Planned | Review. CI runs unit tests, but none cover these calculations yet. |
+| SYS-08 | Consumption calculations shall have automated tests, run in CI. | Implemented | `CORE/drink_monitor/calculations.rs`, tested in `smartcoaster-core/tests/drink_calculations.rs` |
 | SYS-09 | A test build shall provide a command interface over USB serial to operate the inputs, inject weights and faults, and read the device state. | Planned | [Verification plan](VERIFICATION_PLAN.md), section 4 |
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -68,5 +68,5 @@ Three decisions shape the plan:
 - CI builds the bootloader, application, command-line tool and web page, and runs the L0 static checks except ST-4 and
-  ST-6. The `unit and component` job runs UT-MSG, UT-HOST and UT-UTIL, and parts of UT-WGH, UT-SET, UT-LOG, CT-HMI,
-  CT-RTC, CT-LED, CT-STO, CT-MON and UI-SET (without images).
-- T1 to T3 (section 2) are done. All the application logic is in `smartcoaster-core`.
+  ST-6. The `unit and component` job runs all the unit tests (section 3.2), and parts of CT-HMI, CT-RTC, CT-LED, CT-STO,
+  CT-MON and UI-SET (without images).
+- T1 to T4 (section 2) are done. All the application logic is in `smartcoaster-core`.
 - `smartcoaster-core`, `smartcoaster-messages`, `smartcoaster-host-core` and `smartcoaster-shared-utils` build and run
@@ -132,3 +132,3 @@ For reference, release v2026.1.0 uses about 209 KB of flash and 32 KB of static
 | UT-WGH | Weight conversion and calibration | Counts to grams; noise bits discarded; negative loads; sign extension at 24 bits; calibration with no mass placed |
-| UT-SET | Settings values | Round trip of every setting; every option in the menu converts to the value used; unset and corrupt values give the documented default |
+| UT-SET | Settings values | Round trip of every setting; every option in the menu converts to the value used; unset and corrupt values give the default in section 6.2 of the architecture document |
 | UT-LOG | Log records | Encode and decode; records from older firmware still decode; corrupt data gives an error, not a panic |
@@ -655,2 +655,3 @@ the pull request that builds it.
 | SYS-06 | - | Shown by the release workflow running |
+| SYS-08 | UT-CALC | - |
 
```
