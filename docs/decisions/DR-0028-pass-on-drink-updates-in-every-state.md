# DR-0028: Pass on drink updates in every application state

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Follow-up** | [Follow-up 1](#follow-up-1-notice-a-vessel-while-messages-keep-arriving): Proposed, 2026-12-30 |
| **Requirements** | MON-09, from Partial to Implemented. DSP-10, whose status does not change |
| **Related** | Issue [#7](https://github.com/paulhampson/smart-coaster-fw/issues/7). Closes open item OI-0013. Follows [DR-0012](DR-0012-drink-monitor-and-application-component-tests.md) and [DR-0015](DR-0015-simulated-coaster-and-system-tests.md) |

## Context

The application manager reads the drink monitor's updates only while the monitoring screen is shown. In every other
state they stay in their channel, which has room for 10.

```mermaid
flowchart LR
    a["Settings are open:<br/>nobody reads<br/>the drink updates"] --> b["10 are waiting:<br/>the drink monitor<br/>stops"]
    b --> c["It no longer reads<br/>the application channel,<br/>which fills up (20)"]
    c --> d["Button and encoder<br/>input is dropped"]
```

The first part takes 2 to 3 minutes, or about three changes of the target type. After that, only a restart helps, and
drinks are not counted. This has been reproduced on a computer. It has not been tried on a coaster.

## Decision

The application manager reads the drink monitor's updates all the time, next to its states, and passes each one on. The
display gives them to the monitoring screen even while another screen is shown.

```mermaid
flowchart LR
    dm["Drink monitor"] -- "drink updates" --> f
    subgraph am["Application manager, one task"]
        f["Pass on drink updates,<br/>always"]
        s["Application states:<br/>monitoring, settings,<br/>calibration, ..."]
    end
    f -- "application channel" --> d["Display"] --> m["Monitoring screen,<br/>shown or not"]
    s -- "application channel" --> d
```

- **It never waits.** An update is passed on with `publish_immediate`, as now. If it waited for room, it could wait for
  the drink monitor while the drink monitor waits for it.
- **It covers every wait,** also those inside calibration and on the error screen. The states do not need to know about
  it.
- **The display can still time out.** Drink updates count as activity only while the monitoring screen is shown, as now.
  Otherwise the one-minute update would keep the settings on the display for ever.

## User interface

No screen has a new design. What changes is that the monitoring screen is right after the settings are closed. Both
screenshots come from the simulated coaster, the second one with a trial version of this change. The settings were open
for 10 minutes, and then a drink of 150 ml was taken before they were closed.

| Now: the drink is not counted | After: the drink is counted |
|---|---|
| ![0 ml today](../images/decisions/DR-0028-before.png) | ![150 ml today](../images/decisions/DR-0028-after.png) |

The button and encoder also keep working in the settings. The LEDs, the settings screens, the web page and the
command-line tool look the same.

## Why this option

- One place reads the updates, so a new state cannot bring the bug back.
- The monitoring screen is up to date at once when the user returns to it.
- All messages still go through the application manager, as the architecture says.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | Monitoring stops and the coaster can need a restart |
| Read the updates outside monitoring, but discard them | Smallest change to the display | The monitoring screen would be wrong on return. The drink monitor does not send the total, the vessel or the target type again |
| Read them in each state's own loop | No new structure | About ten copies of the same code. Calibration also waits in other places, and a new state could forget it |
| Let the display read the drink monitor's channel directly, as the LEDs do | Fewer messages in the application channel | A larger change to the architecture. The test command `status` reads them from the application channel too |
| Let the drink monitor drop updates when its channel is full | It could never be stopped by a reader | The oldest are dropped, so the monitoring screen could miss a total or a vessel change |
| Longer channels | One number to change | Only delays the bug, and uses more RAM |

## Consequences

- `application_manager.rs` and `display.rs` in `smartcoaster-core` change. The state functions move to a private type in
  the same file, because they and the new part share the publisher.
- Stored data, the update protocol, the host tools and dependencies do not change.
- OI-0013 is closed, because SIM-SOAK no longer has to avoid the bug.
- [#16](https://github.com/paulhampson/smart-coaster-fw/issues/16), about the LEDs after leaving the settings, is not
  part of this change.

## Benefits

- Drinks are counted whatever the user has open.
- The settings can stay open for any time without stopping the coaster.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The application channel is full, and passing on an update drops its oldest message for a task that is behind | Unlikely, moderate. It can already happen on the monitoring screen, and now also in other states | The drink monitor sends at most about 8 updates for one event, and the channel has room for 20. SIM-SOAK would show a lost change of screen |
| More messages for the display while other screens are shown | Certain, minor | A few each minute, as on the monitoring screen |
| Swapping a heavy vessel for the 500 g mass during calibration can be counted as a drink | Possible, minor. It happens today too (WGH-07, Planned), but not once the drink monitor has stopped | Not part of this change |
| The new soak test finds another fault | Possible | Four coasters passed with the trial version. Report anything new as an issue |

## Verification

These fail today and must pass:

- **CT-APP** (MON-09): two tests that are marked as expected failures lose their mark. One checks that updates are read in
  every state. The other spends 30 minutes in the settings with a drink part-way.
- **SIM-SET**: the test that changes the target type three times loses its mark.
- **SIM-SET** (MON-09), new: the drink in the pictures above is counted and shown.
- **SIM-SOAK** (DSP-02): its limits are removed. It stays in the settings for up to 30 minutes, takes drinks there, and
  calibrates.

The existing SIM-SET test for the display timeout checks that the settings still time out.

**On a coaster:** the bench can flash the firmware, but nothing there can operate the coaster yet. So this shows only
that the firmware can be installed. HT-13 will test MON-09 on a coaster.

## Changes to grounding documents

**Requirements**, section 2:

```diff
-| MON-09 | Monitoring shall continue while the user is in the settings menu. | Partial | Monitoring stalls after about 2-3 minutes outside the monitoring screen. See [#7](https://github.com/paulhampson/smart-coaster-fw/issues/7). |
+| MON-09 | Monitoring shall continue while the user is in the settings menu. | Implemented | `CORE/application/application_manager.rs` |
```

**Architecture**, section 5.2, at the end:

```diff
 State changes, calibration steps and drink monitor updates use `publish`. Input, weights, settings changes and
 most other data use `publish_immediate`.
+
+The drink monitor therefore stops if a subscriber does not read its updates. The application manager reads them in every
+state, next to the state functions in section 7.2, and passes them on with `publish_immediate`. It must not wait for
+room in `APP_CHANNEL`, because the drink monitor may be the subscriber that has to make the room.
```

**Architecture**, section 7.3:

```diff
-`DisplayManager` keeps one object for each screen and sends input to the one for the current state. It redraws
-after each message or tick, at most once every 33 ms, and turns the display off when the timeout expires.
+`DisplayManager` keeps one object for each screen and sends input to the one for the current state. Drink monitor updates
+always go to the monitoring screen, so that it is up to date when the user returns to it. The display is redrawn after
+each message or tick, at most once every 33 ms, and turned off when the timeout expires.
```

**Verification plan**, section 3.5:

```diff
-| SIM-SET | Change every setting through the menu, restart, and check each is kept and used |
+| SIM-SET | Change every setting through the menu, restart, and check each is kept and used; take a drink with the settings open |
-| SIM-SOAK | At least 30 simulated days of random but repeatable input, shared between four coasters that run side by side; no panic, no stall, no heap growth |
+| SIM-SOAK | At least 30 simulated days of random but repeatable input, with long visits to the settings, shared between four coasters that run side by side; no panic, no stall, no heap growth |
```

**Verification plan**, section 9:

```diff
-| MON-09 | CT-MON, CT-APP | HT-13 |
+| MON-09 | CT-MON, CT-APP, SIM-SET | HT-13 |
```

**UI specification**, section 2.3:

```diff
-- Button and encoder input, a change of screen, a brightness change and new monitoring data all count as activity.
+- Button and encoder input, a change of screen and a brightness change count as activity. New monitoring data also
+  counts, but only while the monitoring screen is shown.
```

## Follow-up 1: Notice a vessel while messages keep arriving

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-30 |
| **Approved by** | *Name and date, once approved* |
| **Requirements** | MON-02, from Partial to Implemented. MON-09 |
| **Related** | Issue [#53](https://github.com/paulhampson/smart-coaster-fw/issues/53) |

**Context.** With the decision above, a drink taken while Test Mode is open is still not counted. The drink monitor
notices a vessel by comparing each weight with the one before. Any message to it stops that comparison, and it then
starts again without the weight before. Test Mode sends a message with every weight, so no change is ever noticed. The
developer has asked for these drinks to be counted.

This is also the cause of #53, where a single message at the wrong moment hides a vessel being lifted or placed.

**Decision.** The drink monitor keeps the last weight when a message arrives, and compares the next one with it. After a
change, it carries on from the new stable weight.

**User interface.** No screen has a new design. The difference is the same as in the pictures above: on the return to the
monitoring screen, the drink is counted and not missing.

**Alternatives considered**

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | Drinks in Test Mode are missed, and #53 stays |
| Stop Test Mode's weights from reaching the drink monitor | Fewer messages | The application channel goes to all tasks. It would need another channel, and #53 stays |
| Compare each weight with the last stable weight | Also notices a slow change | A scale that drifts by 10 g would look like a vessel being moved |

**Risks**

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Weights put on to try the scale in Test Mode can be counted as drinks, and stay in the total | Likely when Test Mode is used that way, minor | It follows from counting drinks there. Clearing the logged data removes them, and all other drinks |
| Changing masses during calibration is noticed a little more often | Possible, minor | WGH-07 (Planned) covers it |

**Verification.** These fail today, and pass with a trial version:

- **CT-MON** (MON-02): the test for #53 loses its expected-failure mark.
- **CT-MON** (MON-02, MON-09), new: a drink is counted while a message arrives every 250 ms.
- **SIM-SET** (MON-09), new: a drink in Test Mode is counted.

None of this has been tried on a coaster.

**Changes to grounding documents**

Requirements, section 2:

```diff
-| MON-02 | The device shall treat a stable weight change of more than 10 g as a vessel being placed or removed. A weight is stable when 4 consecutive readings are within 5 g. | Partial | `drink_monitoring.rs`. A change that happens at the same moment as a button press, a turn or another message can be missed. See [#53](https://github.com/paulhampson/smart-coaster-fw/issues/53). |
+| MON-02 | The device shall treat a stable weight change of more than 10 g as a vessel being placed or removed. A weight is stable when 4 consecutive readings are within 5 g. | Implemented | `drink_monitoring.rs` |
```

Architecture, section 7.5:

```diff
 A weight is stable when four readings in a row are within 5 g.
+
+Between messages the drink monitor compares each reading with the one before. It keeps the last reading when a message
+arrives, so a change at that moment is not missed.
```

Verification plan, section 3.3 and section 3.5:

```diff
-| CT-MON | Drink monitor | Place, lift, drink, refill; changes just under and over 10 g; unstable readings; totals and last-hour figure restored after a restart; midnight while the vessel is on or off; target changes while running; every message it sends is also drained slowly, to show that a slow reader cannot stop it |
+| CT-MON | Drink monitor | Place, lift, drink, refill; changes just under and over 10 g; unstable readings; a vessel moved while messages arrive; totals and last-hour figure restored after a restart; midnight while the vessel is on or off; target changes while running; every message it sends is also drained slowly, to show that a slow reader cannot stop it |
-| SIM-SET | Change every setting through the menu, restart, and check each is kept and used; take a drink with the settings open |
+| SIM-SET | Change every setting through the menu, restart, and check each is kept and used; take a drink with the settings or Test Mode open |
```
