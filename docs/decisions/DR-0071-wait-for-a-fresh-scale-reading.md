# DR-0071: Read the scale only when a new result has just arrived

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2027-01-01 |
| **Approved by** | Paul Hampson, 2027-01-02 |
| **Requirements** | WGH-01 and WGH-05. No status changes |
| **Related** | Fixes [#126](https://github.com/paulhampson/smart-coaster-fw/issues/126). Follows [DR-0051](DR-0051-report-a-scale-that-stops-answering.md) and [DR-0065](DR-0065-scale-calibration-and-drink-cycle-tests.md). No new dependencies |

## Context

About 1 scale reading in 1,000 is near zero, although nothing has moved. On the test coaster that is an error of almost
2 kg. The likely cause in the issue was that the HX711 puts a new result in place just as the driver starts to read the
old one. **Measurements now show that this is the cause.**

The chip makes a result every 90 ms, and the firmware reads one every 250 ms. So a result is nearly always waiting, and
the driver starts at once, at any point of the chip's cycle. If that is just before the chip replaces the result, the
reading is spoiled.

```mermaid
sequenceDiagram
    participant D as Driver
    participant H as HX711
    Note over H: An old result is waiting, line low
    D->>H: Is the line low? Yes
    Note over H: Replaces its result, line high for 78 us
    D->>H: Clock pulses
    H-->>D: 1 1 1 1 1 1 ...
    Note over H: New result ready, line low
    D->>H: More clock pulses
    H-->>D: 0, then only the first bits of the new result
```

The false reading of -524 in the issue shows the same: 14 ones, a zero, then `111110100`. Those are the first 9 bits of
the real value, -384,874.

### What was measured

A throwaway build ran on the test coaster on 2027-01-01, for 25 minutes. It found the moment of each update, then started
a reading from 900 µs before to 300 µs after it. It used the present driver and a trial of this proposal in turn.

| | Present driver | Trial driver |
|---|---|---|
| Readings | 1,428 | 1,428 |
| **False readings** | **52** | **0** |
| When the false ones began | All from 70 to 230 µs before the update | - |
| Driver errors | 0 | 0 |
| Longest time for a reading | 1.3 ms | 90 ms |

- The false values included -1 and -524, as in the issue.
- The line was high for 74 to 82 µs in each update, and updates came every 89.6 ms.
- A reading takes about 0.2 ms, so one that begins just after an update ends long before the next.

## Decision

The driver waits for the data line to **fall**, which is the moment when a new result is ready, and reads it at once.
Today it waits for the line to be **low**, which is also so for an old result.

- Just before the first clock pulse, the driver checks that the line is still low. If not, the processor was held up until
  the next update, and the driver waits again.
- The limit of 1 second for an answer stays.
- HT-02 no longer allows false readings. It allowed 1% until this fault was fixed.

Only the driver changes in the firmware, in `smartcoaster-core/src/weight/interface/hx711async.rs`.

## User interface

No screen, LED or web page has a new design, and the messages do not change. A scale whose data line is stuck low now shows
the existing scale error. Today it looks like a weight that never changes.

Only the on-target test program, which developers use, prints something else when it finds a false reading. Now, one false
reading passes, and it takes three in a minute to fail:

```text
HT-02 Real scale: passed in 140.2 s
  at rest: 4.00 readings per second, at most 0.9 g from the middle, 1 false of 241, clock line high for at most 18 us
```

After:

```text
HT-02 Real scale: FAILED in 140.2 s
  at rest: 1 of 241 readings are false
  at rest: 4.00 readings per second, at most 0.9 g from the middle, 1 false of 241, clock line high for at most 18 us
```

## Why this option

- It removes the cause, so every use of the scale gets right readings: monitoring, test mode and calibration.
- It was tried on the coaster at exactly the moments that spoil readings today.
- It is a small change in one function.
- Each reading is also newer. Today it can be up to 90 ms old.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | Test mode shows a wrong weight now and then, and the drink monitor depends on its filter |
| Only check the line again just before the first clock pulse | No waiting | It makes the fault much rarer, but an update can still begin just after the check |
| Leave out readings that are far from the others | Also covers other causes | It hides the fault, and delays the notice of a real vessel, which looks the same at first |
| Read every result, and pass on 4 a second | Never an old result | More work for the processor, and a larger change to the weighing task. No better readings |
| Use a PIO state machine of the RP2040 | Exact timing | Much more code, and the start would still have to wait for a new result |

## Consequences

- A reading takes up to 90 ms longer. The period stays 250 ms, so there are still 4 a second. The time between two of them
  varies by up to 90 ms.
- Calibration takes as long as today, because it already waits for each result.
- Calibration still leaves out readings that are far from the others, as a precaution.
- Stored data, the update protocol, the host tools and dependencies do not change.

## Benefits

- No false readings from this cause.
- HT-02 can be strict.
- A data line that is stuck low is reported.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Another HX711 runs more slowly than the one on the test coaster, so a reading takes longer | Likely, minor. The chip is made for 10 results a second, and up to 250 ms is fine | None needed |
| Writing flash holds up the processor until just before the next update | Very unlikely. It would take about 90 ms, and then a start within a few microseconds | The line is checked again just before the first pulse |
| False readings also have a second, rarer cause | Possible, minor | The long run below, and HT-02 from now on |

## Verification

These tests are written first, and must fail on the present driver. The fake HX711 in the tests gets the update that was
measured: the line goes high for 78 µs, and a reading in progress is spoiled.

| Test | Requirement |
|---|---|
| CT-WGH, new: a reading that begins at any moment of the chip's cycle is right | WGH-01 |
| CT-WGH, new: a reading is right if the processor is held up until the next update | WGH-01 |
| CT-WGH, new: a data line that is stuck low is an error | WGH-05 |
| The tests of HT-02's limits, changed: one false reading fails | WGH-01 |

The existing test that a weight is sent at least 4 times a second must still pass.

**On the test coaster, with the final build:** all on-target tests, and then HT-02 again and again until there are more than
10,000 readings. At the old rate about 10 of them would be false. The limit is none, with at least 4 readings a second.

**Will not be tested:** other coasters, and a data line that is really stuck.

## Changes to grounding documents

Applied after approval. REQUIREMENTS.md and UI_SPECIFICATION.md do not change.

````diff
diff --git a/docs/ARCHITECTURE.md b/docs/ARCHITECTURE.md
index 74c9265..1614307 100644
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ -730,11 +730,15 @@ sequenceDiagram
   were saved before, they are saved as soon as they are measured.
 - A calibration with more than 5 g for each step cannot be used, because the drink monitor looks for changes of 10 g. This
   is how a missing mass is found. The request then fails, and the old calibration is kept.
-- Each of the three measurements leaves out readings that are far from the others. The scale gives a false one now and then.
+- Each of the three measurements leaves out readings that are far from the others, in case one is disturbed.
 - The saved values are checked at start-up. If they cannot be used, the scale counts as not calibrated. Firmware before
   [DR-0038](decisions/DR-0038-refuse-bad-calibration-measurements.md) could save numbers of bits such as 192. Only the
   lowest 5 bits of the number count, as they did in that firmware.
-- The HX711 driver waits up to 1 s for a conversion, then returns an error. This is the only scale error that a coaster can
+- The HX711 replaces its result about 11 times a second, and spoils a reading that begins just before that. So the driver
+  waits for the data line to fall, which shows that a new result is ready, and reads it at once. It does not use a result
+  that was already waiting. This takes up to 90 ms, and readings still come 4 times a second
+  ([DR-0071](decisions/DR-0071-wait-for-a-fresh-scale-reading.md)).
+- The HX711 driver waits up to 1 s for a new result, then returns an error. This is the only scale error that a coaster can
   report, because the pins of the RP2040 cannot fail. After an error, the next reading begins 250 ms later.
 - Messages wait in `WEIGHT_CHANNEL` until they are read. A task that has not read for a while gets the last 10 first. So
   `WeighingSystemOverChannel` discards what is waiting before it sends a request, and test mode does so when it opens.
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
index d3e0af7..5d198e8 100644
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -153,7 +153,7 @@ Each test runs one real task with fake neighbours and the virtual clock.
 | ID | Component | Main cases |
 |---|---|---|
 | CT-MON | Drink monitor | Place, lift, drink, refill; changes just under and over 10 g; unstable readings; a vessel moved while messages arrive; the scale failing at start-up, while a weight settles, at rest and during a whole drink; totals and last-hour figure restored after a restart, also with damaged entries in the log; midnight while the vessel is on or off, and a drink just after it; target changes while running, also while the log is cleared; every message it sends is also drained slowly, to show that a slow reader cannot stop it |
-| CT-WGH | Weighing manager, scale and HX711 driver | Reading rate; tare and calibrate; bit-level protocol against a scripted pin; read error, then recovery; scale that stops answering, or answers late; a request just after an error; errors and their ends are logged |
+| CT-WGH | Weighing manager, scale and HX711 driver | Reading rate; tare and calibrate; bit-level protocol against a scripted pin; read error, then recovery; scale that stops answering, or answers late; a reading that begins at any moment of the chip's cycle; a request just after an error; errors and their ends are logged |
 | CT-STO | Settings, history and error log storage | Survive a restart; log wraps and drops the oldest, and the whole day's total is still restored; entries moved from the former log; many settings changed while the log is cleared or entries are moved; 60-second read with a full log; new entries read while the log is cleared; power lost at every flash operation in turn, after which data must still be readable; power lost during a clear, which the next start finishes; errors kept, cleared and read again, also when the power is lost or the area is damaged; settings and history at the same addresses as before the error log; writes and reads that fail, and a display that fails, are logged; what is waiting is written before update mode starts |
 | CT-APP | Application state machine | Every transition in the architecture document; every input in every state; 30 minutes in settings with monitoring still running; quick layout changes while the storage task is busy; input while old log entries are moved; a calibration that fails is logged; the error log is cleared only from the screen that asks first; update mode is started only from the screen that asks first; input in every state while the display is off |
 | CT-LED | LED manager and controller | Pattern for each state, and for a scale error while monitoring; colour at each threshold, and as soon as the monitoring screen opens; brightness; smooth fades at low brightness; 240 frames per second |
@@ -484,7 +484,7 @@ fails the test, even if its own checks pass.
 | ID | Test | Pass when |
 |---|---|---|
 | HT-01 | Start-up | The monitoring wait screen appears within 5 s, with the display on; no errors in the log |
-| HT-02 | Real scale | For 60 s at rest, then 60 s in which settings are saved all the time: readings arrive at least 4 times per second; with no load they stay within 2.5 g of the middle one, except for at most 1% false readings, more than 10 g away; no driver errors; the scale's clock line is never high for more than 60 µs |
+| HT-02 | Real scale | For 60 s at rest, then 60 s in which settings are saved all the time: readings arrive at least 4 times per second; with no load they all stay within 2.5 g of the middle one; no driver errors; the scale's clock line is never high for more than 60 µs |
 | HT-03 | Calibration | Following the screens with injected loads gives a 500 g reading within 1 g, and it survives a reset |
 | HT-04 | Drink cycle | Place 400 g, lift, replace at 250 g: total rises by 150 ml. Refill leaves it unchanged. A 9 g change while the vessel stands on the coaster is ignored |
 | HT-05 | Rates and targets | Day average, last-hour figure and both target types match values calculated by the test |
````

## Follow-up 1: Throw away a reading if the processor was held up

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2027-01-02 |
| **Approved by** | Paul Hampson, 2027-01-02 |
| **Requirements** | WGH-01. Its status does not change |
| **Related** | The second risk in the table above. No new dependencies |

**Context.** Writing flash holds up the processor. If that begins while the driver waits, and ends just before the next
update, the line is still low but the result is old. The update then spoils the reading, as before. The check of the line
just before the first pulse does not notice this. It is very unlikely, and was not seen in 11,639 readings. The developer
has asked to close it now.

**Decision.** The driver measures how long ago the line can have fallen, and throws the reading away if that is too long.

- While it waits for the line to fall, it notes the time every 10 ms. So the last time noted before the line fell is at most
  10 ms too early, unless the processor was held up.
- When the reading is complete, it compares the time with the one noted. Less than 60 ms is fine: the next update comes
  about 90 ms after the last one, so it cannot have begun.
- Otherwise it throws the reading away and waits for the next result. The limit of 1 second covers all of this.

This replaces the check of the line just before the first pulse. It also covers a processor that is held up during the
reading.

```mermaid
flowchart LR
    w["Wait for the line to fall,<br/>note the time every 10 ms"] --> r["Read"] --> q{"Less than 60 ms<br/>since the last<br/>time noted?"}
    q -- yes --> u["Use the reading"]
    q -- no --> w
```

**User interface.** None.

**What was tried.** The fake HX711 in the tests could not show this fault. Its pulses took no time, and holding up the
processor did not stop the timers. With both corrected, a trial gave this:

| | Present driver | Trial driver |
|---|---|---|
| Held up until 80 to 270 µs before the end of the next update | False reading | Right |
| Held up for other times up to 200 ms | Right | Right |
| Held up after the first pulse, for 99.7 ms or longer | False reading | Right |
| Held up after the first pulse, the 12th or the 24th, for other times up to 200 ms | Not fully tried | Right |

**Alternatives considered.**

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Leave it as it is | No change | The developer has asked to close it |
| Do not write flash while the scale is read | No reading is thrown away | The storage and scale tasks must then wait for each other, also during long erases |
| Note the time in an interrupt when the line falls | Exact | Interrupts are off while flash is written, so the time would be late too |
| Read twice and compare | Simple | Two readings that differ do not show which one is right |

**Consequences and risks.**

- After a long hold-up, a reading comes up to 90 ms later. HT-02 checks that there are still 4 a second while settings are
  saved all the time. If there are not, the limits above must change, and this follow-up comes back for approval.
- The processor wakes up to 9 times more for each reading. That is little work.
- An HX711 that makes a result more often than every 60 ms would not be safe. The chip on the coaster is set for 10 a second.
- If the processor is held up for more than 60 µs while the clock line is high, the chip resets. That is a different fault.
  HT-02 watches for it, and this does not change it.

**Verification.** The test is written first, and must fail on the present driver.

| Test | Requirement |
|---|---|
| CT-WGH, new: a reading is right however long the processor is held up, before or during it. It covers more than the test with a processor that is held up until the next update, and replaces it | WGH-01 |
| The fake HX711: a pulse takes 8 µs, and nothing runs while the processor is held up. All tests that use it must pass | WGH-01 |
| On the test coaster, with the final build: all on-target tests, and HT-02 six more times. No false readings, and at least 4 a second | WGH-01 |

**Will not be tested:** this fault on a coaster, because the moment cannot be chosen from outside.

**Changes to grounding documents.** Applied after approval.

````diff
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@
   waits for the data line to fall, which shows that a new result is ready, and reads it at once. It does not use a result
   that was already waiting. This takes up to 90 ms, and readings still come 4 times a second
   ([DR-0071](decisions/DR-0071-wait-for-a-fresh-scale-reading.md)).
+- Writing flash can hold up the processor until the next update. So the driver throws a reading away, and waits for the
+  next result, if it cannot be sure that the reading ended within 60 ms of the line falling.
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@
-a reading that begins at any moment of the chip's cycle;
+a reading that begins at any moment of the chip's cycle, or is held up for any time;
````
