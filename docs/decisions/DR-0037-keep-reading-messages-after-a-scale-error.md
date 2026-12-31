# DR-0037: Keep the drink monitor reading messages after a scale error

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Follow-up** | [Follow-up 1](#follow-up-1-count-a-drink-taken-while-the-scale-fails): Proposed, 2026-12-31 |
| **Requirements** | WGH-05, whose status does not change. WGH-06 stays Planned, with a new note |
| **Related** | Fixes [#14](https://github.com/paulhampson/smart-coaster-fw/issues/14). Not fixed here: [#15](https://github.com/paulhampson/smart-coaster-fw/issues/15), [#57](https://github.com/paulhampson/smart-coaster-fw/issues/57). Follows [DR-0012](DR-0012-drink-monitor-and-application-component-tests.md), [DR-0028](DR-0028-pass-on-drink-updates-in-every-state.md) and [DR-0031](DR-0031-display-timeout-while-monitoring.md) |

## Context

If the scale fails while the drink monitor waits for a steady weight, the drink monitor stops for good. That is just
after a vessel is moved, or at start-up. It then no longer reads the application channel, which has room for 20 messages.
Once that is full, the button and encoder do nothing until a restart.

If the scale fails at any other time, the drink monitor carries on, but in a loop. It sends the error, gets its own error
back through the application manager, tries the scale again and sends the error again, about 4 times a second. Each one
counts as activity, so the display never goes blank.

This has been reproduced on a computer. A coaster cannot show it today, because it does not notice a scale that stops
answering (#57). It will matter once that is fixed.

## Decision

A scale error no longer stops the drink monitor anywhere. It goes back to its main loop, which reads messages and keeps
trying the scale. It sends the error once, when the scale fails, and not again until the scale has worked in between.

```mermaid
flowchart TD
    main["Main loop: read messages,<br/>and read the scale 5 times a second"] -- "weight changed" --> settle["Wait for a<br/>steady weight"]
    settle -- "steady" --> count["Vessel placed or lifted,<br/>count the drink"] --> main
    settle -- "scale fails" --> tell["Send the error, once"]
    main -- "scale fails" --> tell
    tell --> main
```

- **A drink is not lost.** If the scale fails before a weight is steady, the monitor compares the next good reading with
  the last steady weight. It then notices the same change again.
- **At start-up,** it carries on without a first weight. The first steady weight after the error becomes the starting
  point, and is not taken for a vessel being placed.
- **The message stays as it is,** and still asks for a restart. As now, it stays on the screen until a vessel is next
  moved, even if the scale works again before that. Changing that is part of WGH-06.

Only `drink_monitoring.rs` in `smartcoaster-core` changes.

## User interface

No screen has a new design. What changes is what the coaster does while the error is shown. The screenshots come from the
simulated coaster, the second one with a trial version of this change. The scale failed as a vessel was lifted. The
encoder was then turned 30 steps, and the button pressed.

| Now: the button does nothing | After: the button opens the settings |
|---|---|
| ![Scale error](../images/decisions/DR-0037-before.png) | ![Settings menu](../images/decisions/DR-0037-after.png) |

If the scale fails at another time, the display now goes blank after the display timeout, and input turns it on again.
Today the repeated error keeps it on. The UI specification already describes both, so it does not change. The LEDs, the
web page and the command-line tool look the same.

## Why this option

- There is one place that waits, and it always reads messages. A scale error cannot fill the channel again.
- A short fault no longer needs a restart for drinks to be counted.
- It is a small change to one file.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | The coaster can stop responding, once #57 is fixed |
| Read and discard messages in the error loop, as the issue suggests | Smallest change | A request to clear the logged data would be lost. Monitoring would still stop until a restart |
| Drop the subscription after an error | Small | The same drawbacks |
| Go back to the main loop, but still send the error each time | A little less code | The display would never go blank after an error, also where it does today |
| Build WGH-06 as well: clear the message when the scale works, and no longer ask for a restart | The message would always be right | It is a new feature with a new screen text. Calibration and test mode need it too. It can follow separately |

## Consequences

- The `TODO` about error recovery in `drink_monitoring.rs` goes. WGH-06 keeps the rest of that work.
- Stored data, the update protocol, the host tools and dependencies do not change.

## Benefits

- The settings can be opened, and changed, after any scale error while monitoring.
- Drinks are counted again as soon as the scale works.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The message asks for a restart although the scale works again | Possible, minor. It happens today too | WGH-06 |
| The scale drifts by more than 10 g before it fails and is then compared with the last steady weight, so the drift counts as a vessel | Unlikely, minor | None |
| A user does not see the error, because the display went blank | Possible, minor | Input turns the display on again. #15 covers showing the error on the LEDs |

## Verification

These were tried first and fail on today's code. All pass with a trial version.

| Test | Requirement |
|---|---|
| CT-MON, existing: the scale fails while a weight settles, and 40 messages are read. It loses its expected-failure mark | WGH-05 |
| CT-MON, new: the scale has failed from the start. Messages are read, and drinks are counted once it works | WGH-05 |
| CT-MON, new: the scale fails as a vessel is put back. The drink is counted once it works | WGH-05, MON-03 |
| CT-MON, new: each scale error is sent once, however many messages arrive | WGH-05 |
| SIM-ERR, new: the pictures above. The settings open, and the display goes blank after the timeout | WGH-05 |

**On a coaster:** a scale error cannot be caused there (#57). At most, a check on the bench can show that the firmware
still starts. HT-16 will cover the rest later.

## Changes to grounding documents

Applied after approval. The UI specification does not change.

**Requirements**, section 1:

```diff
-| WGH-06 | The device shall recover from a scale error without a restart. | Planned | `TODO - error recovery?` in `drink_monitoring.rs`. Today the user must restart the device. |
+| WGH-06 | The device shall recover from a scale error without a restart. | Planned | While monitoring, drinks are counted again once the scale works, but the message still asks for a restart and stays until a vessel is moved. After an error in calibration or test mode, the user must restart the device. |
```

**Architecture**, section 7.5, in the state diagram:

```diff
-    Error --> [*]: restart needed, see below
+    Error --> VesselPlaced: scale works, stable gain over 10 g
+    Error --> VesselRemoved: scale works, stable loss over 10 g
```

**Architecture**, section 7.5, below it:

```diff
-The error message asks the user to restart the coaster. What the drink monitor does until then depends on when the scale
-failed:
-
-- **While it waited for a stable weight:** it stops for good, and no longer reads its messages
-  ([#14](https://github.com/paulhampson/smart-coaster-fw/issues/14)).
-- **At any other time:** each message it gets makes it try the scale again. If the scale still fails, it sends the error
-  again. If the scale works, monitoring carries on, but the screen shows the error until the vessel is next moved.
+When the scale fails, the drink monitor sends the error once. It must not stop reading its messages, because a full
+`APP_CHANNEL` stops the button and encoder. So it returns to its main loop and keeps trying the scale:
+
+- Once the scale works, it compares the weight with the last stable one, so a drink taken meanwhile is counted.
+- The error message asks the user to restart the coaster. It stays on the screen until a vessel is next moved, even if the
+  scale works before that.
```

**Architecture**, section 10:

```diff
-  - Scale errors during monitoring, calibration and test mode show a message and need a restart.
+  - Scale errors during calibration and test mode show a message and need a restart. During monitoring they show a message,
+    and monitoring carries on once the scale works.
```

**Verification plan**, section 3.3:

```diff
-| CT-MON | Drink monitor | Place, lift, drink, refill; changes just under and over 10 g; unstable readings; a vessel moved while messages arrive; totals and last-hour figure restored after a restart; midnight while the vessel is on or off, and a drink just after it; target changes while running; every message it sends is also drained slowly, to show that a slow reader cannot stop it |
+| CT-MON | Drink monitor | Place, lift, drink, refill; changes just under and over 10 g; unstable readings; a vessel moved while messages arrive; the scale failing at start-up, while a weight settles and at rest; totals and last-hour figure restored after a restart; midnight while the vessel is on or off, and a drink just after it; target changes while running; every message it sends is also drained slowly, to show that a slow reader cannot stop it |
```

## Follow-up 1: Count a drink taken while the scale fails

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-31 |
| **Approved by** | *Name and date, once approved* |
| **Requirements** | WGH-05, MON-02 and MON-03, whose statuses do not change |
| **Related** | Issue [#14](https://github.com/paulhampson/smart-coaster-fw/issues/14) |

**Context.** The decision above counts a drink if the vessel is lifted or put back while the scale works. If all of it
happens while the scale fails, the monitor sees only that the weight is lower than before. It takes this for a vessel
being lifted, so the screen shows no vessel, and the drink is missing until the vessel is next lifted and put back. The
developer has asked for these drinks to be counted.

**Decision.** When the scale works again, the drink monitor always waits for a steady weight and compares it with the last
one from before the error. If it is more than 10 g lower, it looks at whether anything is on the coaster:

```mermaid
flowchart TD
    back["Scale works again,<br/>weight is steady and<br/>over 10 g lower"] --> q{"More than 10 g above<br/>the empty coaster?"}
    q -- "yes" --> drink["Vessel placed.<br/>Count the loss as a drink"]
    q -- "no" --> lifted["Vessel removed"]
```

- **The empty coaster** is the weight when a vessel was last lifted. Before the first time, it is 0 g, which is what
  calibration sets.
- **Only the first steady weight after an error** is treated like this. At any other time, a loss of weight is still a
  vessel being lifted.

**User interface.** No screen has a new design. The screenshots come from the simulated coaster, the second one with a
trial version. With 400 g on the coaster, the scale failed. The vessel was lifted, 150 ml were drunk, and it was put back.
Then the scale worked again.

| Without this follow-up | With it |
|---|---|
| ![No vessel, 0 ml today](../images/decisions/DR-0037-1-before.png) | ![Vessel, 150 ml today](../images/decisions/DR-0037-1-after.png) |

The LEDs follow the new total. The web page and the command-line tool look the same.

**Alternatives considered**

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing, and document the gap | No change | The developer has asked for the drink to be counted |
| Always compare with 0 g | No weight to remember | If the scale has drifted by more than 10 g, a lifted vessel would count as one big drink |
| Treat a lower weight as a drink at any time | One rule | Taking a spoon out of a glass would count as a drink |

**Risks**

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Something else taken off during the fault, such as a spoon, or a lighter vessel put on, counts as a drink | Unlikely, minor. Swapping vessels already counts today | None |
| The scale has drifted by more than 10 g, and the first vessel since the start is lifted during a fault. Its whole weight counts as a drink | Very unlikely, moderate | None. Once a vessel has been lifted normally, the drift is known |
| A drink of 10 g or less is not noticed at once | Possible, minor | It is counted when the vessel is next put back |
| A drink followed by a refill during the fault is not counted, or only in part | Possible, minor | It cannot be seen from the weights |

**Verification.** The first and last fail without this follow-up. All pass with a trial version.

| Test | Requirement |
|---|---|
| CT-MON, new: a drink taken during a scale fault is counted once the scale works, with and without an earlier lift | WGH-05, MON-03 |
| CT-MON, new: a vessel lifted during a fault is not a drink, also when the scale has drifted | WGH-05, MON-02 |
| CT-MON, new: once the scale has worked again, a loss of weight is a vessel being lifted, as before | WGH-05, MON-02 |
| SIM-ERR, new: the pictures above | WGH-05, MON-03 |

None of this can be tried on a coaster until #57 is fixed.

**Changes to grounding documents**

Architecture, section 7.5, in the state diagram and in the list below it:

```diff
-    Error --> VesselPlaced: scale works, stable gain over 10 g
-    Error --> VesselRemoved: scale works, stable loss over 10 g
+    Error --> VesselPlaced: scale works, stable gain over 10 g,<br/>or loss over 10 g with a vessel on
+    Error --> VesselRemoved: scale works, stable loss over 10 g,<br/>nothing on
```

```diff
-- Once the scale works, it compares the weight with the last stable one, so a drink taken meanwhile is counted.
+- Once the scale works, it waits for a stable weight and compares it with the last one. If the weight is over 10 g lower,
+  but still over 10 g more than the empty coaster, the vessel was lifted and put back unseen. The loss counts as a drink.
+  The empty coaster is the weight when a vessel was last removed, or 0 g before that.
```

UI specification, section 5.1:

```diff
-| Vessel placed | A stable increase of more than 10 g | Changes layout | Opens settings |
+| Vessel placed | A stable increase of more than 10 g. After a scale error, also a decrease that leaves a vessel on the coaster | Changes layout | Opens settings |
```

Verification plan, sections 3.3 and 9:

```diff
-the scale failing at start-up, while a weight settles and at rest;
+the scale failing at start-up, while a weight settles, at rest and during a whole drink;
```

```diff
-| MON-03 | UT-CALC, CT-MON | HT-04 |
+| MON-03 | UT-CALC, CT-MON, SIM-ERR | HT-04 |
```
