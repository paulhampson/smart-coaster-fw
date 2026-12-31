# DR-0051: Report a scale that stops answering, and ignore errors from before a request

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-31 |
| **Approved by** | *Waiting for approval* |
| **Requirements** | WGH-05, which becomes Implemented |
| **Related** | Fixes [#57](https://github.com/paulhampson/smart-coaster-fw/issues/57) and [#60](https://github.com/paulhampson/smart-coaster-fw/issues/60). Follows [DR-0014](DR-0014-weighing-storage-led-input-clock-component-tests.md), [DR-0037](DR-0037-keep-reading-messages-after-a-scale-error.md) and [DR-0050](DR-0050-show-scale-errors-on-the-leds.md) |

## Context

**A dead scale is never reported (#57).** The HX711 pulls its data line low when a reading is ready. The driver waits for
that with no time limit. If the chip is broken or unplugged, the line stays high, and the wait never ends. No error is
sent, so the user sees no message. All the work on showing scale errors has no effect on a coaster today.

**An old error can fail a new request (#60).** Messages from the scale wait in a channel until they are read. The
application manager reads them only during calibration and in test mode. An error from up to about 2.5 s earlier can still
be waiting there. It is then taken as the answer to a new request, although the scale works again. The user sees an error
screen that only a restart leaves.

Once the first fault is fixed, the second can happen on a coaster. So they are fixed together.

## Decision

1. **The driver waits at most 1 second** for a reading. After that it returns an error. The weighing task sends the error
   and tries again after its usual 250 ms.
2. **A request starts clean.** Before the application manager sends a calibration request, it discards the messages that
   are waiting. Test mode does the same when it opens.
3. **A request takes only its own reply.** The error of a regular reading that was already under way does not fail it.

```mermaid
sequenceDiagram
    participant AM as Application manager
    participant CH as Waiting messages
    participant WM as Weighing task
    participant HX as HX711
    WM->>HX: Regular reading
    Note over HX: No answer for 1 s
    WM-->>CH: Reading failed
    Note over HX: Works again
    AM->>CH: Discard what is waiting
    AM->>WM: Tare
    Note over AM: Ignores the failure<br/>of a regular reading
    WM->>HX: 20 readings
    WM-->>AM: Tare completed
```

**Why 1 second.** A reading takes 100 ms, or 400 ms after the chip has been reset. A flash erase can hold up the
processor for up to 400 ms more. One second leaves some room above both together.

**After a long fault,** the weighing task does not catch up on the readings that it missed. Without this, it would read as
fast as it can for almost as long as the fault lasted.

Only code in `smartcoaster-core` changes: the driver, the weighing task, the channel proxy, and one line for test mode.

## User interface

No screen has a new design. The coaster now shows the existing error screens when the scale stops answering. The pictures
come from the real screen code.

| Scale stops answering | Now | After, within about 2 seconds |
|---|---|---|
| While monitoring | ![Monitoring](../images/decisions/DR-0051-monitoring-now.png) | ![Scale reading failed. Restart device](../images/decisions/DR-0051-monitoring-after.png) |
| | Looks normal, but no drink is noticed | |
| During calibration | ![Please wait](../images/decisions/DR-0051-calibration-now.png) | ![Scale calibration failed](../images/decisions/DR-0051-calibration-after.png) |
| | Stays like this until a restart | |
| In test mode | ![Test mode](../images/decisions/DR-0051-test-mode-now.png) | ![Scale reading failed](../images/decisions/DR-0051-test-mode-after.png) |
| | The weight stops changing | |

In all three, the LEDs then pulse red, as they already do for a scale error:

![Red ring](../images/decisions/DR-0050-after-bright.png)

If the scale failed and works again just before calibration or test mode is opened, no error is shown.

The messages, and what the user must do about them, do not change. The UI specification already describes them. The web page
and the command-line tool do not change.

## Why this option

- The time limit is at the one place that can wait for ever, so every use of the scale gets it.
- Discarding old messages and checking the reply each cover a case that the other does not. An error can be sent before the
  request, or just after it by a reading that was already under way.
- The messages between the tasks do not change.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | A broken scale looks like a working coaster that counts nothing |
| A time limit in each task that uses the scale | The driver does not change | Three limits in place of one. The weighing task would still wait for ever, and could not recover |
| A shorter limit, such as 300 ms | The error shows sooner | A reset of the chip, or a flash erase, would give false errors |
| Report only after several failures in a row | Fewer false errors | One second is already ten missed readings |
| Only discard old messages (#60) | Smallest change | A reading that is under way can still fail the request |
| Give each request a number, and repeat it in the reply | Exact, also with two tasks making requests | Only one task makes requests. The kind of request is enough |
| Leave test mode as it is | One line less | It has the same fault, and it also ends in a restart |
| Build WGH-06 as well, so that no error needs a restart | Better for the user | A new feature, with new screens or messages. It can follow |

## Consequences

- A coaster can now show scale errors. DR-0037 and DR-0050 take effect on it for the first time.
- If the scale does not answer at start-up, the coaster now starts, shows the error and can be used. Today the drink monitor
  waits for ever, which also stops the button and encoder after a while.
- Stored data, the update protocol, the host tools and dependencies do not change.

## Benefits

- The user finds out that the scale has failed, on the screen and on the LEDs.
- A short fault no longer spoils the next calibration.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A working scale takes over 1 s to answer, and an error is shown for no reason | Unlikely, minor while monitoring | Run it on the test coaster and count the errors |
| A short fault while monitoring leaves "Restart device" on the screen until a vessel is moved, although the scale works again | Possible, minor | Drinks are counted meanwhile (DR-0037). WGH-06 covers the message |
| A fault of the data line that holds it low is not noticed. Readings then look like a constant weight | Unlikely, and no change from today | None. The pull-up holds the line high if the chip is unplugged |

## Verification

All but one fail on today's code. The late answer already passes, and guards the time limit. All pass with a trial
version.

| Test | Requirement |
|---|---|
| CT-WGH, existing: a scale that stops answering gives an error. It loses its expected-failure mark | WGH-05 |
| CT-WGH, existing: an old error does not fail a new request. It loses its expected-failure mark | WGH-05 |
| CT-WGH, new: each calibration request fails in time if the scale does not answer | WGH-05 |
| CT-WGH, new: the error of a regular reading does not fail a request | WGH-05 |
| CT-WGH, new: after a fault of 6 s, readings come at the usual rate again | WGH-01, WGH-05 |
| CT-WGH, new: an answer that takes 0.8 s is not an error | WGH-05 |
| CT-APP, new: an old error does not stop test mode | WGH-05, SYS-02 |

**On a coaster:** hold the data line of the HX711 high with the RP2040's input override, as
[DR-0020](DR-0020-encoder-input-override.md) does for the encoder. Check that the error appears while monitoring and during
calibration, and that readings return after the override ends. Also check that no error appears during normal use.

## Changes to grounding documents

To be applied after approval. The UI specification does not change.

**Requirements**, section 1:

```diff
-| WGH-05 | The device shall show an error message if a scale reading or calibration fails. | Partial | A scale that stops answering is not reported. See [#57](https://github.com/paulhampson/smart-coaster-fw/issues/57). An error from before calibration can make it fail. See [#60](https://github.com/paulhampson/smart-coaster-fw/issues/60). |
+| WGH-05 | The device shall show an error message if a scale reading or calibration fails. | Implemented | `CORE/weight/interface/hx711async.rs`, `CORE/weight/messaging.rs`, `drink_monitoring.rs`, `application_manager.rs` |
```

**Architecture**, section 7.4:

```diff
-- The HX711 driver waits for a conversion with no time limit, so if the scale stops answering, neither a reading nor an
-  error is sent ([#57](https://github.com/paulhampson/smart-coaster-fw/issues/57)).
-  The driver reports only pin errors, and the pins of the RP2040 cannot fail, so the coaster cannot report a scale error
-  today.
-- Replies wait in `WEIGHT_CHANNEL` until they are read. A task that has not read for a while gets the last 10 first, and
-  takes an old error among them as the answer to a new request
-  ([#60](https://github.com/paulhampson/smart-coaster-fw/issues/60)).
-- Replies do not say which request they answer. This is safe only while one task at a time makes requests.
+- The HX711 driver waits up to 1 s for a conversion, then returns an error. This is the only scale error that a coaster can
+  report, because the pins of the RP2040 cannot fail. After an error, the next reading begins 250 ms later.
+- Messages wait in `WEIGHT_CHANNEL` until they are read. A task that has not read for a while gets the last 10 first. So
+  `WeighingSystemOverChannel` discards what is waiting before it sends a request, and test mode does so when it opens.
+- A reply names the kind of request, and a request takes only a reply of its own kind. It ignores the failure of a regular
+  reading. Replies do not say which task asked, so only one task at a time may make requests.
```

**Architecture**, section 3.3, in the class diagram:

```diff
         get_reading()
+        discard_old_readings()
```

**Verification plan**, section 3.3:

```diff
-| CT-WGH | Weighing manager, scale and HX711 driver | Reading rate; tare and calibrate; bit-level protocol against a scripted pin; read error, then recovery; scale that stops answering |
+| CT-WGH | Weighing manager, scale and HX711 driver | Reading rate; tare and calibrate; bit-level protocol against a scripted pin; read error, then recovery; scale that stops answering, or answers late; a request just after an error |
```
