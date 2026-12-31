# DR-0037: Keep the drink monitor reading messages after a scale error

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Follow-up** | [Follow-up 1](#follow-up-1-count-a-drink-taken-while-the-scale-fails): Approved, 2026-12-31 |
| **Follow-up** | [Follow-up 2](#follow-up-2-show-a-warning-icon-after-the-scale-has-failed): Approved, 2026-12-31 |
| **Follow-up** | [Follow-up 3](#follow-up-3-only-a-nearly-empty-coaster-sets-the-empty-weight): Approved, 2026-12-31 |
| **Follow-up** | [Follow-up 4](#follow-up-4-let-the-user-choose-the-limit-of-the-empty-coaster): Proposed, 2026-12-31 |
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
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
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

## Follow-up 2: Show a warning icon after the scale has failed

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | DSP-17, new |
| **Related** | Issue [#14](https://github.com/paulhampson/smart-coaster-fw/issues/14). An error log is separate: [#100](https://github.com/paulhampson/smart-coaster-fw/issues/100) |

**Context.** With follow-up 1, the screen goes back to the normal figures by itself, and a drink may have been worked out
from the weights before and after a fault. Nothing then shows that the scale has failed. The developer has asked for a
small warning icon in the status bar until things are back to normal.

**Decision.** The status bar shows a warning icon from the moment the scale fails until **a vessel is next placed normally**.
That is a vessel being put down, with the scale working since the steady weight before it. From then on, the coaster has
seen the whole change for itself.

```mermaid
stateDiagram-v2
    direction LR
    [*] --> NoIcon
    NoIcon --> Icon: scale fails
    Icon --> Icon: scale works again,<br/>vessel lifted, new day
    Icon --> NoIcon: vessel placed normally
```

- The first steady weight after the error does not remove the icon, even if it counts as a drink.
- The icon is not kept through a restart.
- The drink monitor decides, and tells the screen with a new update, `ScaleWarning`. It does not count as activity for the
  display timeout.

**User interface.** The icon is 11 x 10 pixels, to the left of the time. It is on all five layouts and with the error
message. The screenshots come from the real screen code, with a trial version.

| | Scale error | Working again, layout 1 | Working again, layout 5 |
|---|---|---|---|
| **Now** | ![Error](../images/decisions/DR-0037-2-error-now.png) | ![Layout 1](../images/decisions/DR-0037-2-placed-now.png) | As after, without the icon |
| **After** | ![Error with icon](../images/decisions/DR-0037-2-error.png) | ![Layout 1 with icon](../images/decisions/DR-0037-2-placed.png) | ![Layout 5 with icon](../images/decisions/DR-0037-2-layout-5.png) |

Only the monitoring screen has a status bar, so the settings and other screens do not show it. The LEDs, the web page and
the command-line tool do not change.

**Alternatives considered**

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | The user cannot tell that the scale has failed |
| Remove the icon as soon as the scale works | Simplest | The error message is shown then anyway, and stays until a vessel is moved. The icon would add nothing |
| Remove it after a time, or at midnight | Seen by more users | Arbitrary. It could go while the scale is still failing, or stay long after all is well |
| Keep it until the user confirms it | It cannot be missed | Needs a new screen or menu item. The error log would serve this better |
| An icon from the library already used | No drawing of our own | Its smallest icons are too tall for the status bar, which is 10 pixels high |

**Risks**

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The user does not know what the icon means | Possible, minor | The error message comes with it. The error log can explain more |
| A calibration that fails also shows the icon, because the drink monitor sees it as a scale error | Possible, minor | None. Something did go wrong with the scale |
| It takes the place planned for the cup icon (DSP-14) | Unlikely, minor | There are about 20 free pixels to its left |

**Verification.** Before the code is accepted, each test is seen to fail without the part it checks.

| Test | Requirement |
|---|---|
| CT-MON, new: the warning is sent once, stays through a recovery, a second error, a lifted vessel and the regular updates, and ends when a vessel is placed normally | DSP-17 |
| UI-MON: reference images of all five layouts with the icon are new. The one of the scale error changes | DSP-17 |
| SIM-ERR: the test of follow-up 1 also checks that the icon is on the screen, and goes after the next normal drink | DSP-17 |

**Changes to grounding documents**

Requirements, section 4:

```diff
+| DSP-17 | The top status bar shall show a warning icon from when the scale fails until a vessel is next placed with the scale working. | Implemented | `monitoring/top_status_bar.rs`, `drink_monitoring.rs` |
```

Architecture, section 7.5, at the end of the list about scale errors:

```diff
+- It sends `ScaleWarning` when the scale fails, and again when a vessel is next placed with the scale working since the
+  last stable weight. The status bar shows a warning icon in between.
```

UI specification, section 5, first paragraph. The picture of the scale error in section 5.1 also gets the icon:

```diff
 Monitoring is the normal state after start-up. The top 10 pixels are a status bar with the date on the left and the
 time on the right (DSP-01).
+
+A warning icon to the left of the time shows that the scale has failed (DSP-17). It stays until a vessel is next placed with
+the scale working, also on the layouts in 5.2.
```

Verification plan, section 9:

```diff
+| DSP-17 | CT-MON, UI-MON, SIM-ERR | HT-16 |
```

## Follow-up 3: Only a nearly empty coaster sets the empty weight

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | WGH-05 and MON-03, whose statuses do not change |
| **Related** | Issue [#14](https://github.com/paulhampson/smart-coaster-fw/issues/14). Changes one rule of [follow-up 1](#follow-up-1-count-a-drink-taken-while-the-scale-fails) |

**Context.** Follow-up 1 takes the weight when a vessel was last lifted as the empty coaster. Any loss of more than 10 g
counts as a vessel being lifted, also a spoon taken out of a glass. If that leaves 470 g, the empty coaster is taken to be
470 g. A drink from the glass during a scale fault then looks like a lifted vessel, and is not counted when the scale works
again. The developer has decided that only near-empty weights shall set the empty weight.

**Decision.** The empty weight changes only if the coaster shows **30 g or less, above or below 0,** when a vessel is lifted.
At any other weight, it stays as it was. Nothing else in follow-up 1 changes.

30 g is three times the smallest change that counts as a vessel. That leaves room for a scale that has drifted, and most
glasses and cups weigh more.

**User interface.** No screen has a new design. The difference is the one in the pictures of follow-up 1: after the fault,
the screen shows the vessel and the drink, where it showed no vessel and missed the drink.

**Alternatives considered**

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | The drink is missed until the vessel is next lifted and put back |
| Always use 0 g | Simplest | If the scale has drifted by more than 10 g, a vessel lifted during a fault counts as one big drink |
| A limit of 10 g | Nothing but an empty coaster is so light | The drift that the empty weight is there for would be left out |
| A limit of 50 g or more | Allows more drift | A light cup with something taken out could be taken for the empty coaster |

**Risks**

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The scale has drifted by more than 30 g, and a vessel is lifted during a fault. Its whole weight counts as a drink | Very unlikely, moderate | None. All weights are wrong by then, and the scale needs calibration |
| Something is taken out of a very light cup, and 30 g or less is left. A drink from it during a fault is missed until it is next put back | Very unlikely, minor | None |
| The weight of the spoon counts as part of the drink | Likely in this case, minor | None. It is the same without a fault |

**Verification.** This fails without the follow-up, and passes with a trial version.

| Test | Requirement |
|---|---|
| CT-MON, new: a spoon is lifted out of a glass of 500 g, leaving 470 g. The glass is drunk from during a fault. The drink is counted once the scale works | WGH-05, MON-03 |

The tests of follow-up 1 with a scale that has drifted by 15 g still pass. None of this can be tried on a coaster until #57
is fixed.

**Changes to grounding documents**

Architecture, section 7.5:

```diff
-  The empty coaster is the weight when a vessel was last removed, or 0 g before that.
+  The empty coaster is the last weight of 30 g or less when a vessel was removed, or 0 g before that. More than 30 g is a
+  vessel that something was taken out of.
```

## Follow-up 4: Let the user choose the limit of the empty coaster

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-31 |
| **Approved by** | *Name and date, once approved* |
| **Requirements** | SET-15, new |
| **Related** | Issue [#14](https://github.com/paulhampson/smart-coaster-fw/issues/14). Makes the 30 g of [follow-up 3](#follow-up-3-only-a-nearly-empty-coaster-sets-the-empty-weight) a setting |

**Context.** Follow-up 3 takes a weight of 30 g or less for the empty coaster. The best limit depends on the user's vessels: a
light cup needs a lower one, and a scale that drifts needs a higher one. The developer has asked for a setting, entered as a
number of three digits.

**Decision.** Device & System gets a new item, **Empty up to**. It opens the number screen that the targets use, with **three
digits, from 10 to 999 g**. The default is 30 g, as now.

- Each digit is changed on its own, then the user chooses Save or Cancel. The value stops at 10 and at 999.
- The drink monitor reads the limit at start-up, and uses a new one from the next time a vessel is lifted.
- The developer has set the minimum of 10 g. A smaller change does not count as a vessel either.
- **Stored data:** it is a new entry with the next free key, 11, of type `u32` in grams, like the targets. Settings that are
  already stored do not change. A coaster that has none uses 30 g. Older firmware does not read the key.
- The test command `setting` gets the name `empty-limit`, and takes 10 to 999.
- **Number screen:** subtracting more than is left gives 0 today only because release builds let the number wrap round. A
  debug build stops there. With a default of 30 g, turning the first digit back does this at once, so the screen now
  does the subtraction safely. The targets behave as before, and the empty limit stops at 10 g.

**User interface.** These are reference images from the real screen code, with a trial version.

| Menu now | Menu after | New item highlighted |
|---|---|---|
| ![Device and System](../images/decisions/DR-0037-4-now.png) | ![With the new item](../images/decisions/DR-0037-4-after.png) | ![New item highlighted](../images/decisions/DR-0037-4-selected.png) |

Pressing the button on the new item opens this screen, which is new:

| Moving between digits | Editing a digit | Save highlighted |
|---|---|---|
| ![First digit underlined](../images/decisions/DR-0037-4-digit.png) | ![Second digit inverted](../images/decisions/DR-0037-4-editing.png) | ![Save highlighted](../images/decisions/DR-0037-4-save.png) |

The LEDs, the web page and the command-line tool do not change.

**Alternatives considered**

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing, and keep 30 g | One item less in the menu | The developer has asked for a setting |
| A list in the menu with 10, 20, 30, 50 and 100 g | Fewer steps, and the menu shows the value. No limit so high that it undoes follow-up 3 | The developer has decided on a number field |
| Allow a limit below 10 g | The empty weight could be kept at 0 g | The developer has decided on 10 g. A lower limit would leave out the drift that the empty weight is there for |
| A lower maximum, such as 200 g | Keeps out limits that make little sense | The highest useful limit depends on the vessels. The number screen already works with any range, so this is easy to change |
| Put it under Drink Monitoring | Next to the other monitoring settings | That page would no longer fit on the screen without scrolling. The limit is about the scale, so it is next to Calibration |
| Another name, such as `Empty limit` | Shorter | With the number, `Empty up to 030 g` reads as a sentence and explains itself |

**Risks**

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The user does not know what the setting does | Likely, minor. It matters only after a scale error | The default suits most users. The UI specification explains it |
| With a high limit, a light vessel, or one that something was taken out of, is taken for the empty coaster. A drink during a fault is then missed until the vessel is next put back | Possible, minor. It takes a limit above the weight of a vessel | It is the user's choice. The UI specification says what the limit does |
| With a limit below the drift of the scale, a vessel lifted during a fault can count as one big drink | Unlikely, moderate | The same |
| The menu does not show the value | Certain, minor. The targets do not show theirs either | Pressing the button shows it |

**Verification.** Before the code is accepted, each test is seen to fail without the part it checks.

| Test | Requirement |
|---|---|
| UI-SET, new: the number screen stops at 10 and at 999, and saves the limit | SET-15 |
| CT-MON, new: the limit is used when it is stored, when it is changed while running, and when it is missing | SET-15 |
| CT-STO: the test of all settings and their keys also covers the new one | NVM-01 |
| UI-MENU: one new reference image. Five of the same page change, because the new item is on them | SET-15 |
| UI-SET: eight new reference images, of each digit, Save and Cancel | SET-15 |
| CT-APP: the test of screens that are entered and left also covers this one | SET-15 |
| SIM-SET, new: the limit is entered on the coaster, kept through a restart, and used | SET-15, NVM-01 |

**Changes to grounding documents**

Requirements, section 5:

```diff
+| SET-15 | The user shall be able to set the most weight that counts as an empty coaster after a scale error, from 10 to 999 g. | Implemented | `CORE/storage/settings/mod.rs`, `settings_screens/set_number.rs` |
```

Architecture, section 6.2:

```diff
+| 11 | `EmptyCoasterLimitGrams` | u32 | Drink monitor | 30 |
```

Architecture, section 7.5:

```diff
-  The empty coaster is the last weight of 30 g or less when a vessel was removed, or 0 g before that. More than 30 g is a
-  vessel that something was taken out of.
+  The empty coaster is the last weight up to a limit when a vessel was removed, or 0 g before that. More than the limit is
+  a vessel that something was taken out of. The user sets the limit (`EmptyCoasterLimitGrams`).
```

UI specification, section 3, in the state diagram:

```diff
-    state "Target, Target time, Confirmation,<br/>Date and time, Calibration,<br/>Test mode, Heap status, About" as Screen
+    state "Target, Target time, Confirmation,<br/>Date and time, Calibration, Empty limit,<br/>Test mode, Heap status, About" as Screen
```

UI specification, section 6.1, after Calibration. The picture of the scrolled Device & System menu also changes:

```diff
+| | Empty up to | Action | Empty limit screen (7.1) | 30 g |
```

UI specification, section 7.1. It also gets the picture of the new screen:

```diff
-### 7.1 Target
+### 7.1 Target and empty limit
```

```diff
-| Target type | Title | Range | Digits |
+| Setting | Title | Range | Digits |
 |---|---|---|---|
-| Daily | `Daily Target` | 0 to 10000 ml/day | 5 |
-| Hourly | `Hourly Target` | 0 to 1000 ml/hour | 4 |
+| Daily target | `Daily Target` | 0 to 10000 ml/day | 5 |
+| Hourly target | `Hourly Target` | 0 to 1000 ml/hour | 4 |
+| Empty limit | `Empty up to` | 10 to 999 g | 3 |
```

```diff
-- The value stops at the ends of the range. Subtracting more than is left gives 0.
+- The value stops at the ends of the range. Subtracting more than is left gives the lowest value.
+- **The empty limit** matters only after a scale error (SET-15). The last weight up to this limit when a vessel was lifted
+  counts as the empty coaster. More than that is a vessel that something was taken out of. The coaster uses this to tell a
+  drink during the error from a lifted vessel.
```

Verification plan, section 4.2, the names of `setting get|set`:

```diff
-`layout`, `target-type`,
+`layout`, `empty-limit`, `target-type`,
```

Verification plan, section 9:

```diff
+| SET-15 | CT-MON, CT-APP, UI-MENU, UI-SET, SIM-SET | HT-10 |
```
