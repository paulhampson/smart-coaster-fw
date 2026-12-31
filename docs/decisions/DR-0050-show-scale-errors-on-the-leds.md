# DR-0050: Pulse the LEDs red while the monitoring screen shows a scale error

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | LED-02, whose text and status do not change. LED-01 gets a note |
| **Related** | Fixes [#15](https://github.com/paulhampson/smart-coaster-fw/issues/15). Not fixed here: [#16](https://github.com/paulhampson/smart-coaster-fw/issues/16), [#57](https://github.com/paulhampson/smart-coaster-fw/issues/57). Follows [DR-0014](DR-0014-weighing-storage-led-input-clock-component-tests.md) and [DR-0037](DR-0037-keep-reading-messages-after-a-scale-error.md) |

## Context

If the scale fails while monitoring, the screen shows an error but the LEDs carry on showing progress, which can be green.
In calibration and test mode, the same fault makes the LEDs pulse red.

The cause is that a scale error while monitoring is a substate of monitoring, not a change to the error screen. The LED
task ignores the substate. This has been reproduced on a computer. A coaster cannot show it today, because it does not
notice a scale that stops answering (#57). It will matter once that is fixed.

## Decision

While the monitoring screen shows the scale error, the LEDs pulse red, with the same pattern as the error screen.

```mermaid
stateDiagram-v2
    direction LR
    state "Progress colours" as P
    state "Red pulse" as E
    state "Settings and other screens:<br/>their own pattern" as S
    P --> E: scale fails
    E --> P: scale works, and<br/>a vessel is moved
    E --> S: open settings
    S --> E: back to monitoring,<br/>error still shown
    P --> S: open settings
    S --> P: back to monitoring
```

- **It ends with the message.** Both stay until a vessel is next moved with the scale working, as DR-0037 describes. The
  LEDs then show progress again, also while the warning icon is still on the screen.
- **Other screens keep their patterns.** If the scale fails while the settings are open, the LEDs stay purple. They pulse
  red as soon as the user goes back to monitoring.
- **Brightness** applies as it does to every pattern. With LED Brightness set to Off, the LEDs stay off.

Only `led_manager.rs` in `smartcoaster-core` changes. It remembers whether the last substate was an error.

## User interface

The LED ring while the monitoring screen shows the scale error. These are drawings, not photographs.

| Now: progress, here green, 0.25 turns a second |
|---|
| ![Green ring](../images/decisions/DR-0050-now.png) |

After: all 12 LEDs are the same red (255, 0, 0). They go from dark to bright and back about 2.5 times a second.

| Dark | Half way | Bright |
|---|---|---|
| ![Dark ring](../images/decisions/DR-0050-after-dark.png) | ![Dim red ring](../images/decisions/DR-0050-after-half.png) | ![Bright red ring](../images/decisions/DR-0050-after-bright.png) |

The screen does not change. It shows this at the same time:

![Scale error](../images/ui/mon-error.png)

The web page and the command-line tool do not change.

## Why this option

- An error looks the same on the LEDs wherever it happens.
- The LEDs and the message always agree, because they follow the same update.
- The LEDs are not affected by the display timeout, so the error can still be seen when the screen has gone blank.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | Green LEDs say that all is well when nothing is being measured |
| Stop the pulse as soon as the scale works | The LEDs show progress sooner | The screen would still say that the scale has failed. That belongs with WGH-06 |
| Pulse for as long as the warning icon is shown | The user is less likely to miss a short fault | Hides progress although drinks are being counted again |
| Pulse on every screen, also in settings | Seen sooner | Hides the patterns of calibration and other screens, and no message there would explain it |
| Change to the full error screen | The LEDs need no change | That screen ignores input and needs a restart. DR-0037 made the coaster carry on |

## Consequences

- Stored data, the update protocol, the host tools and dependencies do not change.
- #16 stays open. After leaving the settings with no error, the LEDs still wait for the drink monitor.

## Benefits

- A scale fault can be seen from across the room.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The pulse goes on until a vessel is moved, although the scale works again. This may annoy a user, for example at night | Possible, minor | Moving the vessel ends it. WGH-06 covers clearing the message sooner |
| Fast red pulsing is mistaken for "far behind target", which is also red | Unlikely, minor | That pattern rotates. The screen explains the error |

## Verification

The first three fail on today's code. All pass with a trial version.

| Test | Requirement |
|---|---|
| CT-LED, existing: a scale error while monitoring gives the red pulse. It loses its expected-failure mark. It also checks that the regular updates do not hide the pulse, and that it ends when a vessel is placed or lifted | LED-02 |
| CT-LED, new: an error in settings leaves the LEDs purple, and they pulse on going back to monitoring | LED-02 |
| SIM-ERR, existing: a scale fault while monitoring also turns the LEDs red, and again after a visit to the settings | LED-02 |

**On a coaster:** a scale error cannot be caused there (#57), so the pulse cannot be checked. HT-16 will cover it later.

## Changes to grounding documents

Applied after approval.

**Requirements**, section 6:

```diff
-| LED-01 | While monitoring, the LED ring shall show [...] | Implemented | `CORE/application/led_manager.rs`. In the final hour before the target time, the remaining amount is used instead. |
+| LED-01 | While monitoring, the LED ring shall show [...] | Implemented | `CORE/application/led_manager.rs`. In the final hour before the target time, the remaining amount is used instead. While a scale error is shown, the error pattern of LED-02 is used. |
```

**Architecture**, section 7.8:

```diff
-| Error screen | Pulsing red |
+| Error screen, and monitoring while it shows a scale error | Pulsing red |
```

**UI specification**, section 8:

```diff
-| Error screen | Red (255, 0, 0) | Pulsing, 2.5 times/s |
+| Error screen, and scale error while monitoring | Red (255, 0, 0) | Pulsing, 2.5 times/s |
```

```diff
+- **A scale error while monitoring** pulses for as long as the message is on the monitoring screen (5.1). In the settings
+  and on other screens, the LEDs keep the pattern of that screen.
```

**Verification plan**, sections 3.3 and 9:

```diff
-| CT-LED | LED manager and controller | Pattern for each state; colour at each threshold; brightness; 30 frames per second |
+| CT-LED | LED manager and controller | Pattern for each state, and for a scale error while monitoring; colour at each threshold; brightness; 30 frames per second |
```

```diff
-| LED-02 | CT-LED | HT-15, HT-16 |
+| LED-02 | CT-LED, SIM-ERR | HT-15, HT-16 |
```
