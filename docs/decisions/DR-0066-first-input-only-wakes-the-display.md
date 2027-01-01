# DR-0066: Let the first input only wake the display

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2027-01-01 |
| **Approved by** | *Not yet.* The first version, in which the input task and the display manager shared an object, was not approved (Paul Hampson, 2027-01-01). This version uses messages only |
| **Requirements** | DSP-10, from Partial to Implemented |
| **Related** | Fixes [#18](https://github.com/paulhampson/smart-coaster-fw/issues/18). Follows [DR-0031](DR-0031-display-timeout-while-monitoring.md), which left this open, and [DR-0029](DR-0029-debounce-each-input-line.md) |

## Context

When the display has timed out, the first press or turn wakes it and is also carried out. The user acts on a screen that
they cannot see. A press opens the settings or changes a setting, and a turn changes the layout.

Two screens are worse, because the display stays blank there:

- **Calibration:** input does not wake the display, but a press goes on to the next step. The coaster can be tared, or
  calibrated, without the user seeing it.
- **Full-screen errors:** nothing but a restart brings the message back.

The display manager cannot solve this alone. In calibration, and for the 2 s hold that leaves test mode, the application
manager reads the button itself.

## Decision

The display manager tells the application manager when the display turns off or on. All input already goes to the
application manager first, so it decides what to do with it. **Everything is exchanged as messages.**

- **The first press or encoder step** while the display is off is not passed on. The application manager sends a message
  that turns the display on. The next input counts, even if it comes before the picture is back.
- **The release** of a press that was ignored is ignored too, however long the button was held.
- **This holds in every state,** also in calibration, in test mode and on the full-screen errors.
- **Each step of calibration** now counts as activity, as a change of screen does. Otherwise the display could go blank
  while the user is calibrating.

```mermaid
sequenceDiagram
    actor U as User
    participant AM as ApplicationManager
    participant DI as DisplayManager

    DI->>AM: UI_ACTION_CHANNEL DisplayIsOn(false)
    DI->>DI: Turn the display off
    U->>AM: HMI_CHANNEL press
    AM->>DI: APP_CHANNEL WakeDisplay
    DI->>DI: Turn the display on
    DI->>AM: UI_ACTION_CHANNEL DisplayIsOn(true)
    U->>AM: HMI_CHANNEL release
    Note over AM: Ignored
    U->>AM: HMI_CHANNEL press
    AM->>DI: APP_CHANNEL HmiInput, as now
```

There are two new messages and no new channel:

| Message | Channel | Meaning |
|---|---|---|
| `UiRequestMessage::DisplayIsOn(bool)` | `UI_ACTION_CHANNEL` | The display has turned on or off, for any reason |
| `ApplicationMessage::WakeDisplay` | `APP_CHANNEL` | Input that only turns the display on |

In the application manager, one small type reads both channels for every state. It remembers whether the display is on, and
gives the states only the input that counts.

## User interface

No screen looks different. What changes is **what the first input does when the display is blank**:

| Blank display, and | Before the input | First input, now | First input, after | Second input, after |
|---|---|---|---|---|
| a press while monitoring | ![Blank](../images/decisions/DR-0066-blank.png) | ![Settings menu](../images/decisions/DR-0066-menu.png) | ![Layout 1](../images/decisions/DR-0066-layout-1.png) | ![Settings menu](../images/decisions/DR-0066-menu.png) |
| a turn while monitoring | ![Blank](../images/decisions/DR-0066-blank.png) | ![Layout 2](../images/decisions/DR-0066-layout-2.png) | ![Layout 1](../images/decisions/DR-0066-layout-1.png) | ![Layout 2](../images/decisions/DR-0066-layout-2.png) |
| a press in calibration | ![Blank](../images/decisions/DR-0066-blank.png) | ![Blank](../images/decisions/DR-0066-blank.png) It tares, unseen | ![Remove items](../images/decisions/DR-0066-calibration-1.png) | ![Please wait](../images/decisions/DR-0066-calibration-2.png) |
| a press or turn on an error screen | ![Blank](../images/decisions/DR-0066-blank.png) | ![Blank](../images/decisions/DR-0066-blank.png) | ![Error](../images/decisions/DR-0066-error.png) | ![Error](../images/decisions/DR-0066-error.png) |

The pictures are reference images from the real screen code, enlarged. The blank one is drawn. The LEDs do not change.

## Why this option

- Tasks stay independent. The input task does not know about the display, and the display does not know who uses the
  button.
- The application manager already decides where input goes, and it is the one that uses the button in calibration and test
  mode. So one check covers every state.
- It uses the two channels that already join these tasks.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change for users who are used to it | Settings can be changed by accident, and the coaster can be tared unseen |
| Share an object between the input task and the display manager (the first version of this record) | One check before any other task sees the input | It ties two tasks together outside the messages. Not approved |
| Drop the input in the display manager, as #18 suggests | Smallest change, in one file | A press would still go on with calibration, and a hold would still leave test mode, because the display manager does not handle those |
| Leave calibration and the error screens as they are | Smaller change for users | DSP-10 stays Partial, and a press on a blank display can still tare the coaster |
| Ignore all steps until the encoder has been still for a moment | Turning by several steps only wakes the display | A user who keeps turning sees no effect at first, and a pause length has to be chosen. It can be added later |

## Consequences

- `application_manager.rs`, `display.rs` and the two lists of messages in `smartcoaster-core` change. The input task does
  not.
- In calibration, in test mode and on the error screens, the application manager now also reads `UI_ACTION_CHANNEL`. Until
  now, what was sent there waited for the next state. No screen sends anything in these states.
- A user who knows the coaster well must press once more when the display is blank.
- On a coaster whose display is broken, the first input after the timeout also has no effect.
- Stored data, the bootloader, the update protocol, the host tools and dependencies do not change.

## Benefits

- Nothing changes that the user cannot see.
- A full-screen error can be read again without a restart.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A turn of several steps wakes the display with the first one, and the others change the layout or the highlight | Likely, minor. The user sees it happen, and can turn back | None now. See the last alternative |
| Input comes just as the display turns off | Unlikely, minor. It is either carried out or only wakes the display. Either way the display comes on | None |
| A message is lost because a channel is full, so that the application manager is wrong about the display | Very unlikely, minor. At most one input is ignored or carried out wrongly, because each input puts it right | If `APP_CHANNEL` is full, the next input tries again to turn the display on |

## Verification

These are written first. They pass with a trial version, which is not on this branch. With it, all other tests of
`smartcoaster-core` and of the simulated coaster pass too, including the soak test. The SIM-SET tests fail on today's code.
The others need the new messages, so they are first run with the messages added but not yet used.

| Test | Requirement |
|---|---|
| CT-APP, new: the application manager is told that the display is off. In each state, each kind of input only sends `WakeDisplay`, and the input after it is passed on. Also the release after a press, and several quick steps | DSP-10 |
| CT-APP, new: a press that wakes the display does not go on with calibration, and a hold does not leave test mode. Input on the error screen sends `WakeDisplay` | DSP-10, WGH-02, SYS-02 |
| CT-DSP, new: the display manager says when it turns the display off and on, and `WakeDisplay` brings the picture back. A step of calibration restarts the timeout | DSP-10 |
| SIM-SET, four new: the whole application while monitoring, in the settings, in test mode, and in calibration and on its error screen. The first input changes nothing and the second does | DSP-10, WGH-02, SYS-02 |

**Existing tests that must change.** They rely on the first input being carried out. None of their checks is loosened, and
no reference image changes.

| Test | Change |
|---|---|
| `display_timeout` and `display_timeout_while_monitoring` in SIM-SET | They no longer turn back after the turn that wakes the display, because it does not move the highlight |
| `a_day_of_drinks_is_counted` in SIM-DAY | Wakes the display before it turns to the next layout |
| SIM-SOAK | Wakes the display after a long wait in the settings, if it is blank |

**On a coaster:** the test image will be run on the test coaster with a timeout of 5 minutes, using its commands to press
and turn. The pull request will say what was seen.

## Changes to grounding documents

Applied after approval.

**Requirements:**

```diff
-| DSP-10 | The display shall turn off after a settable period of inactivity and turn on again on user input. | Partial | Input does not turn it on again during calibration or on a full-screen error. |
+| DSP-10 | The display shall turn off after a settable period of inactivity and turn on again on user input. | Implemented | `hmi/display.rs`, `application_manager.rs`. The input that turns it on does nothing else |
```

**UI specification,** section 2.3:

```diff
-- Button and encoder input, a change of screen and a brightness change count as activity. On the monitoring screen, so
-  do a vessel being placed or lifted, and the scale failing. New figures do not.
+- Button and encoder input, a change of screen, a step of calibration and a brightness change count as activity. On the
+  monitoring screen, so do a vessel being placed or lifted, and the scale failing. New figures do not.
+- While the display is on, other input in calibration and input on the full-screen errors (7.7) do not count as activity.
-- Any activity turns the display back on. **Input is also carried out**, so a press on a blank monitoring screen opens
-  the settings menu.
-- Calibration and the full-screen errors (7.7) are exceptions: input there does not count as activity or turn the
-  display back on.
+- Any activity turns the display back on. **The first press or encoder step only does that**, on every screen. It is not
+  carried out, and nor is the release of that press. The next input is.
```

Section 7.7:

```diff
-Both error screens ignore all input. The coaster must be restarted.
+On both error screens, input only turns the display back on (2.3). The coaster must be restarted.
```

**Architecture,** section 5. This makes the rule on messages explicit:

```diff
 Tasks do not share data directly. They use broadcast channels (`PubSubChannel`), a `Watch` for the time, a
 `Signal` for setting the clock, and mutex-protected stores.
+
+**Tasks tell each other things only by messages.** A `Watch` or a `Signal` that carries one counts as a message. Do not add
+a flag or an object that two tasks share, because it ties them together. The stores hold data to keep, and are not a way to
+pass on events or state.
```

Section 5.1:

```diff
-`ApplicationManager` is the hub. Input goes to it first, and it passes input on to the display. It is the only
-publisher on `APP_CHANNEL`, so there is one place that decides the application state.
+`ApplicationManager` is the hub. Input goes to it first. It knows from the display manager's messages whether the display
+is on, and decides whether input goes to the display, is used by the current state, or only turns the display on. It is
+the only publisher on `APP_CHANNEL`, so there is one place that decides the application state.
```

Section 7.3, after the sentence on a full `APP_CHANNEL`:

```diff
+While the display is off, input is not passed on. `DisplayManager` sends `DisplayIsOn` when the display turns off or on.
+The first press or step after it turned off makes `ApplicationManager` send `WakeDisplay` instead, and the release of that
+press is ignored. This happens before the state functions in section 7.2 get the input, so it holds in every state.
```

**Verification plan:**

```diff
-| CT-APP | Application state machine | (...) update mode is started only from the screen that asks first |
+| CT-APP | Application state machine | (...) update mode is started only from the screen that asks first; input in every state while the display is off |
-| CT-DSP | Display manager and changed rows | (...) a disturbed row and a failed write are repaired |
+| CT-DSP | Display manager and changed rows | (...) a disturbed row and a failed write are repaired; it says when the display turns off and on |
-| SIM-SET | (...) start update mode through the menu |
+| SIM-SET | (...) start update mode through the menu; wake the display with each input, on each kind of screen |
-| HT-14 | Display timeout | With a 5-minute timeout the monitoring screen blanks at 5 minutes ± 5 s, and wakes on input and when a vessel is lifted |
+| HT-14 | Display timeout | With a 5-minute timeout the monitoring screen blanks at 5 minutes ± 5 s, and wakes on input, which does nothing else, and when a vessel is lifted |
-| DSP-10 | CT-APP, SIM-SET | HT-14 |
+| DSP-10 | CT-APP, CT-DSP, SIM-SET | HT-14 |
```
