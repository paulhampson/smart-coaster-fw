# DR-0036: Start the new day before anything uses the total, and send the reset

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | MON-05, from Partial to Implemented. TGT-04, whose status does not change |
| **Related** | Issues [#12](https://github.com/paulhampson/smart-coaster-fw/issues/12) and [#54](https://github.com/paulhampson/smart-coaster-fw/issues/54). Follows [DR-0009](DR-0009-drink-calculations.md) and [DR-0012](DR-0012-drink-monitor-and-application-component-tests.md) |

## Context

The drink monitor updates its figures every minute, after each drink, and after some other events. The first update
after midnight sets the day's total to 0, but too late and without telling anyone:

- **The total is not sent** (#12). The screen shows yesterday's total until the next drink.
- **The target is worked out first** (#12), from yesterday's total. The target rate, the amount to drink and the LED
  colour are wrong for one more minute.
- **A drink is added first** (#54). A drink after midnight, but before that first update, is added to yesterday's total
  and lost with it.

All three have been reproduced on a computer. None has been tried on a coaster.

## Decision

Every update checks for a new day before it does anything else, and sends the total when it resets it. The drink is added
after that check.

```mermaid
flowchart LR
    subgraph now["Now"]
        direction TB
        a1["Add the drink"] --> a2["Targets"] --> a3["New day?<br/>Total = 0"] --> a4["Average rate"]
    end
    subgraph after["After"]
        direction TB
        b1["New day?<br/>Total = 0, and send it"] --> b2["Add the drink"] --> b3["Targets"] --> b4["Average rate"]
    end
    now ~~~ after
```

- **One time for the whole update.** The clock is read once, so that midnight cannot fall between two of the steps.
- **When it happens does not change.** The reset still comes with the first update after midnight, so within a minute.
  Test HT-06 in the verification plan allows 60 s.
- **The total is sent only when the date changes.** Other updates send the same messages as today.

#54 is included because adding the drink after the check is part of putting the steps in the right order.

## User interface

No screen has a new design. The numbers on it are right. The screenshots come from the simulated coaster, the ones on the
right with a trial version of this change.

**After midnight, with no drink yet.** Yesterday's total was 1250 ml, and the daily target is 2000 ml by 20:00. These are
the five layouts, one below the other, just after the first update of the new day.

| Now | After |
|---|---|
| ![Yesterday's total of 1250 ml, and a target of 38 ml an hour](../images/decisions/DR-0036-before.png) | ![A total of 0 ml, and a target of 100 ml an hour](../images/decisions/DR-0036-after.png) |

Today the target rate and the amount to drink correct themselves a minute later. The total and the progress bar stay
wrong until the next drink.

**A drink of 200 ml a few seconds after midnight.**

| Now | After |
|---|---|
| ![0 ml today](../images/decisions/DR-0036-drink-before.png) | ![200 ml today](../images/decisions/DR-0036-drink-after.png) |

**LED ring,** in the first example, for the minute after the first update. These are drawings, not photographs. The three
fades turn at 0.25 turns a second in both. Today the ring turns amber a minute later. The colours and their limits do not
change.

| Now: green, 38 ml an hour behind | After: amber, 100 ml an hour behind |
|---|---|
| ![Green ring](../images/decisions/DR-0036-leds-before.png) | ![Amber ring](../images/decisions/DR-0036-leds-after.png) |

The settings screens, the web page and the command-line tool do not change.

## Why this option

- One change of order fixes all three faults, in one place that every update goes through.
- It adds no timer and no new kind of message.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | The screen can show the wrong total all night, and MON-05 stays unmet |
| Only send the total after the reset | Smallest change | The first target of the day stays wrong, and drinks just after midnight are still lost |
| Fix #12, and leave #54 for later | Smaller change | The same lines would be changed twice, and MON-05 would stay Partial |
| Send the total with every update | Would also correct a screen that missed a message | One more message each minute for every task. The total changes only with a drink, a new day or a cleared log, and each would send it |
| Wake up exactly at midnight | The reset shows at once, not within a minute | Needs a timer that follows changes of the clock. HT-06 accepts 60 s |
| Let the screen set its total to 0 when the date changes | The reset shows at once | Two places would decide what today's total is |

## Consequences

- `drink_monitoring.rs` in `smartcoaster-core` changes. No other source file does.
- Stored data keeps its format. The log records of the first update of a day, and of a drink just after midnight, now
  hold the new day's total and target.
- Dependencies, the update protocol and the host tools do not change.

## Benefits

- The total, target and LEDs are right from the first update of the day.
- A drink just after midnight is counted.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Setting the clock to another date also resets the total, and the screen now shows it at once. Setting the date back does not bring the total back until a restart | Only when the date is set, minor. The total is already reset today, but the screen hides it until the next drink | Not part of this change |
| One more message in the drink monitor's channel, which has room for 10 | Once a day, minor | The application manager and the LEDs read it all the time. SIM-SOAK covers many midnights |

## Verification

These fail today, and pass with the trial version:

- **CT-MON** (MON-05, MON-06): `a_new_day_starts_at_midnight` loses its expected-failure mark for #12. It checks that a
  total of 0 is sent, and that the first target uses it.
- **CT-MON** (MON-05): `a_drink_just_after_midnight_is_in_the_new_total` loses its mark for #54.
- **SIM-DAY** (MON-05), new step: at 00:01:10 the total, rates, target and log are compared with the test's own values,
  and the screen with a new reference image.

**On a coaster:** the bench can flash the firmware, but nothing there can set the clock or operate the coaster yet. HT-06
will test midnight on a coaster.

## Changes to grounding documents

**Requirements**, section 2:

```diff
-| MON-05 | The device shall keep a total for the current day and reset it at midnight. | Partial | The total resets, but the display keeps showing the old one until the next drink. See [#12](https://github.com/paulhampson/smart-coaster-fw/issues/12). A drink in the first minute after midnight can be left out of the new total. See [#54](https://github.com/paulhampson/smart-coaster-fw/issues/54). |
+| MON-05 | The device shall keep a total for the current day and reset it at midnight. | Implemented | `drink_monitoring.rs`. The reset comes with the first update after midnight, within 60 s. |
```

**Architecture**, section 7.5:

```diff
-Every 60 seconds the drink monitor also recalculates the last-hour figure from the log, updates the targets and
-rate, resets the total if the date has changed, and writes a log entry:
+Every 60 seconds the drink monitor also recalculates the last-hour figure from the log, updates the targets and
+rate, and writes a log entry. Every update, also one for a drink, first checks whether the date has changed. If it has,
+the total is set to 0 and sent as `TotalConsumed`, before a drink is added or a target is worked out:
```

**Verification plan**, section 3.3, in the row for CT-MON:

```diff
-midnight while the vessel is on or off;
+midnight while the vessel is on or off, and a drink just after it;
```

**UI specification**, section 5.2:

```diff
-| `ml today`, `today's total ml` | Total since midnight | 1, 2, 3 |
+| `ml today`, `today's total ml` | Total since midnight. Returns to 0 within a minute after midnight. | 1, 2, 3 |
```
