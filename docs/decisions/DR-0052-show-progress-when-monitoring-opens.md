# DR-0052: Show progress on the LEDs as soon as the monitoring screen opens

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | LED-01, whose text and status do not change |
| **Related** | Fixes [#16](https://github.com/paulhampson/smart-coaster-fw/issues/16). Follows [DR-0050](DR-0050-show-scale-errors-on-the-leds.md), which left it open. Touches on [#57](https://github.com/paulhampson/smart-coaster-fw/issues/57) |

## Context

After the user leaves the settings, the LEDs can stay purple although the monitoring screen is open.

The LED task does nothing when the monitoring screen opens, unless there is a scale error. It waits for the next message
from the drink monitor. The issue, written from reading the code, says that this can take 60 s. In fact the drink monitor
also sends its figures when the monitoring screen opens, so the wait is usually too short to see. But it cannot do that
while it waits for a steady weight.

Measured on the simulated coaster, from the monitoring screen opening until the purple goes:

| When the settings are left | LEDs stay purple for |
|---|---|
| Nothing moves on the scale | Less than 0.05 s |
| A vessel is lifted at that moment | 0.5 s |
| The weight keeps changing, such as while a vessel is held on the coaster or the table shakes | 5.5 s in one run. There is no upper limit |

So the fault is real, but rarer than the issue suggests. It has not been measured on a coaster.

## Decision

When the monitoring screen opens, the LED task shows the pattern at once, from what it already knows:

```mermaid
flowchart LR
    open["Monitoring<br/>screen opens"] --> error{"Scale error<br/>shown?"}
    error -- yes --> red["Red pulse,<br/>as now"]
    error -- no --> known{"Anything received from the<br/>drink monitor since the start?"}
    known -- yes --> progress["Progress colour from<br/>the latest figures"]
    known -- no --> off["Off, until<br/>it is"]
```

- **The figures are up to date.** The LED task already receives the drink monitor's figures on every screen, and keeps
  them. When new ones arrive, the colour follows them, as it does now.
- **Starting does not change.** The monitoring screen first opens before the drink monitor has sent anything. The LEDs
  then stay off, as now. Without this check they would turn green with no figures behind it, and stay green if the scale
  never answers (#57).

Only `led_manager.rs` in `smartcoaster-core` changes.

## User interface

The LED ring just after the settings are left, while the weight is not steady. These are drawings, not photographs.

| Now: still the steady purple of the settings | After: progress at once. Here green, 0.25 turns a second |
|---|---|
| ![Purple ring](../images/decisions/DR-0052-now.png) | ![Green ring](../images/decisions/DR-0052-after.png) |

The colours, speeds and limits do not change. Amber and red appear in the same way. The coaster's screen, the web page and
the command-line tool do not change.

## Why this option

- It is small, and does not depend on what the drink monitor is doing.
- DR-0050 already shows a scale error in the same way when the monitoring screen opens.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change, and the fault is rare | The LEDs show the wrong screen for as long as the weight is unsteady |
| Always use the stored figures, as the issue suggests | One condition less | Green LEDs at the start, before anything is known |
| Let the drink monitor answer while it waits for a steady weight | Also fixes delays for other messages | A larger change to how drinks are measured. The LEDs would still depend on another task |

## Consequences

- Stored data, the update protocol, the host tools and dependencies do not change.
- The drink monitor still sends its figures when the monitoring screen opens. The screen needs them.

## Benefits

- The LEDs always match the screen that is open.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The colour is briefly out of date, for example after a target is changed while the weight is unsteady | Unlikely, minor | It is corrected by the next update. The number on the screen is just as old |

## Verification

The first two are to be seen to fail on today's code before the change.

| Test | Requirement |
|---|---|
| CT-LED, existing: progress is shown as soon as the settings are left. It loses its expected-failure mark. It also checks that figures sent while the settings are open are used | LED-01 |
| SIM-SET, new: the settings are left while the weight is unsteady, and the LEDs show progress | LED-01 |
| CT-LED, new: when the monitoring screen first opens, the LEDs stay off until the drink monitor sends something. This passes today, and guards against a false green | LED-01 |

**On a coaster:** the same steps as the SIM-SET test, with the test firmware and an injected unsteady weight, before and
after the change.

## Changes to grounding documents

Applied after approval. The requirements and the architecture do not change.

**UI specification**, section 8:

```diff
+- **When the monitoring screen opens,** the LEDs show progress at once, from the latest figures. After a start they stay
+  off until there are some.
```

**Verification plan**, sections 3.3, 3.5 and 9:

```diff
-| CT-LED | LED manager and controller | Pattern for each state, and for a scale error while monitoring; colour at each threshold; brightness; 30 frames per second |
+| CT-LED | LED manager and controller | Pattern for each state, and for a scale error while monitoring; colour at each threshold, and as soon as the monitoring screen opens; brightness; 30 frames per second |
```

```diff
-| SIM-SET | Change every setting through the menu, restart, and check each is kept and used; take a drink with the settings or Test Mode open |
+| SIM-SET | Change every setting through the menu, restart, and check each is kept and used; take a drink with the settings or Test Mode open; leave the settings while the weight is unsteady |
```

```diff
-| LED-01 | CT-LED | HT-15 |
+| LED-01 | CT-LED, SIM-SET | HT-15 |
```
