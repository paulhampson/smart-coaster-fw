# DR-0066: Let the first input only wake the display

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2027-01-01 |
| **Approved by** | *Not yet* |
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

While the display is off, the input task does not pass on input. It only tells the display to turn on.

- **The first press or encoder step** wakes the display and does nothing else. The next one counts, even if it comes
  before the picture is back.
- **The release** of a press that was ignored is ignored too, however long the button was held.
- **This holds on every screen,** also in calibration, in test mode and on the full-screen errors.
- **In calibration and on the error screens,** all input now counts as activity, as it does on the other screens.

```mermaid
flowchart LR
    i["Press, release<br/>or step"] --> t["Input task:<br/>restart the timeout"]
    t --> q{"Display off, or release<br/>of an ignored press?"}
    q -- yes --> w["Only wakes the display"]
    q -- no --> a["Passed on, as now"]
```

The display manager and the input task share a small new object, `DISPLAY_WAKE` in `CORE/hmi/display_wake.rs`. It holds
whether the display is off, and a signal that there was input.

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

- All input passes through the input task, so one check covers every screen, including new ones.
- The state functions of the application manager and the screens do not change.
- Calibration can no longer go on unseen.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change for users who are used to it | Settings can be changed by accident, and the coaster can be tared unseen |
| Drop the input in the display manager, as #18 suggests | Smallest change, in one file, with nothing shared between tasks | A press would still go on with calibration, and a hold would still leave test mode, because the display manager does not handle those |
| As above, and let the screens time the hold and ask for the next calibration step | Nothing shared between tasks. All input is then handled by screens | A larger change to calibration and test mode, and to most of their tests |
| Leave calibration and the error screens as they are | Smaller change for users | DSP-10 stays Partial, and a press on a blank display can still tare the coaster |
| Ignore all steps until the encoder has been still for a moment | Turning by several steps only wakes the display | A user who keeps turning sees no effect at first, and a pause length has to be chosen. It can be added later |

## Consequences

- `inputs.rs` and `display.rs` in `smartcoaster-core` change, and `display_wake.rs` is new.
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
| Input comes just as the display turns off | Unlikely, minor. It counts if it came before the display started to clear, and otherwise only wakes it. Either way the display comes on | The state changes before the display is cleared |
| The display and the input task disagree about whether it is off | Very unlikely, serious: input would be lost | Input always marks the display as on, so at most one is ignored. The soak test checks that input keeps working for days |

## Verification

These are written first. They fail today and pass with a trial version, which is not on this branch. With it, all other
tests of `smartcoaster-core` and of the simulated coaster pass too, including the soak test.

| Test | Requirement |
|---|---|
| CT-HMI, new: the input task and the display manager run together with fake pins. Once the display is blank, a press and its release, a long hold, and the first of several quick steps are not passed on. The next input is | DSP-10 |
| SIM-SET, new: monitoring. The first turn leaves the layout, and the first press does not open the settings. The second ones do | DSP-10 |
| SIM-SET, new: settings. The first press does not change a setting, and the first turn does not move the highlight | DSP-10 |
| SIM-SET, new: test mode. The first 2 s hold does not leave it. The second does | DSP-10, SYS-02 |
| SIM-SET, new: calibration and its error. The first press does not go on, a turn restarts the timeout, and the error is shown again after input | DSP-10, WGH-02 |

**Existing tests that must change.** They rely on the first input being carried out. None of their checks is loosened, and
no reference image changes.

| Test | Change |
|---|---|
| `display_timeout` and `display_timeout_while_monitoring` in SIM-SET | They no longer turn back after the turn that wakes the display, because it does not move the highlight |
| `a_day_of_drinks_is_counted` in SIM-DAY | Wakes the display before it turns to the next layout |
| `input.rs` in CT-HMI | Its fake pins move to a shared file, so that the new test can use them. Its tests do not change |
| SIM-SOAK | Wakes the display after a long wait in the settings, if it is blank |

**On a coaster:** the test image will be run on the test coaster with a timeout of 5 minutes, using its commands to press
and turn. The pull request will say what was seen.

## Changes to grounding documents

Applied after approval.

**Requirements:**

```diff
-| DSP-10 | The display shall turn off after a settable period of inactivity and turn on again on user input. | Partial | Input does not turn it on again during calibration or on a full-screen error. |
+| DSP-10 | The display shall turn off after a settable period of inactivity and turn on again on user input. | Implemented | `hmi/display.rs`, `hmi/display_wake.rs`. The input that turns it on does nothing else |
```

**UI specification,** section 2.3:

```diff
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

**Architecture,** section 4, the `display_task` row, and section 5:

```diff
-| `display_task` | `DisplayManager` | Every 200 ms, application messages, each clock update |
+| `display_task` | `DisplayManager` | Every 200 ms, application messages, each clock update, each input |
```

```diff
-Tasks do not share data directly. They use broadcast channels (`PubSubChannel`), a `Watch` for the time, a
-`Signal` for setting the clock, and mutex-protected stores.
+Tasks do not share data directly. They use broadcast channels (`PubSubChannel`), a `Watch` for the time, a
+`Signal` for setting the clock, mutex-protected stores, and `DISPLAY_WAKE`, which is described in section 7.3.
```

Section 7.3, after "the application manager discards the input rather than waiting":

```diff
+While the display is off, the input task does not send input on. `DISPLAY_WAKE` in `CORE/hmi/display_wake.rs` tells it that
+the display is off, and tells `DisplayManager` about each input, so that it turns the display on and restarts the timeout.
+The check is in the input task because in calibration and test mode the application manager reads the button itself.
```

**Verification plan:**

```diff
-| CT-HMI | Debouncer and encoder | (...) button held at start-up; button and encoder used together |
+| CT-HMI | Debouncer and encoder | (...) button held at start-up; button and encoder used together; input while the display is off |
-| SIM-SET | (...) start update mode through the menu |
+| SIM-SET | (...) start update mode through the menu; wake the display with each input, on each kind of screen |
-| HT-14 | Display timeout | With a 5-minute timeout the monitoring screen blanks at 5 minutes ± 5 s, and wakes on input and when a vessel is lifted |
+| HT-14 | Display timeout | With a 5-minute timeout the monitoring screen blanks at 5 minutes ± 5 s, and wakes on input, which does nothing else, and when a vessel is lifted |
-| DSP-10 | CT-APP, SIM-SET | HT-14 |
+| DSP-10 | CT-APP, CT-HMI, SIM-SET | HT-14 |
```
