# DR-0027: Use the display timeout that the menu shows

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Requirements** | SET-07 becomes Implemented. DSP-10 stays Partial, because of [#8](https://github.com/paulhampson/smart-coaster-fw/issues/8) |
| **Related** | Fixes [#9](https://github.com/paulhampson/smart-coaster-fw/issues/9) and [#13](https://github.com/paulhampson/smart-coaster-fw/issues/13). Not fixed here: [#8](https://github.com/paulhampson/smart-coaster-fw/issues/8) and [#45](https://github.com/paulhampson/smart-coaster-fw/issues/45). Tests from [DR-0009](DR-0009-drink-calculations.md) and [DR-0010](DR-0010-display-recorder-and-golden-images.md) |

## Context

The display does not use the timeout that the menu shows, in two cases:

- **A timeout was just chosen (#9).** The display manager works out the seconds in a number that can only hold up to 255.
  The result is much too short until the coaster restarts. The right value is saved, so a restart corrects it.
- **No timeout was ever chosen (#13).** The menu shows 30 minutes, but the display uses 15. Each has its own default.

Three tests already show these faults, marked as expected failures.

## Decision

- **Chosen timeout:** work out the seconds in a 64-bit number, so that it cannot overflow. One small function does this
  both at start-up and when a timeout is chosen.
- **Default:** use 30 minutes everywhere. The display manager uses the menu's `DisplayTimeoutOptions::DEFAULT`, and its
  own default of 15 is removed.

```mermaid
flowchart LR
    a["Timeout chosen<br/>in the menu"] --> d["Minutes to seconds,<br/>in one function"]
    b["Timeout saved<br/>earlier"] --> d
    c["None saved:<br/>the menu's default, 30"] --> d
    d --> e["Timeout used<br/>by the display"]
```

Only `smartcoaster-core/src/hmi/display.rs` changes.

## User interface

No screen looks different. What changes is **when the display goes blank** after the last activity:

| Shown in the menu | Now, until a restart | After |
|---|---|---|
| 5 min, just chosen | 44 s | 5 min |
| 10 min, just chosen | 88 s | 10 min |
| 15 min, just chosen | 132 s | 15 min |
| 30 min, just chosen | 8 s | 30 min |
| 60 min, just chosen | 16 s | 60 min |
| 30 min, never chosen | 15 min, also after a restart | 30 min |

For example, on a coaster where no timeout was ever chosen, with the settings left open:

| | 14 minutes | 16 minutes | 31 minutes |
|---|---|---|---|
| **Now** | ![Settings, showing 30 min](../images/decisions/DR-0027-on.png) | ![Blank](../images/decisions/DR-0027-blank.png) | ![Blank](../images/decisions/DR-0027-blank.png) |
| **After** | ![Settings, showing 30 min](../images/decisions/DR-0027-on.png) | ![Settings, showing 30 min](../images/decisions/DR-0027-on.png) | ![Blank](../images/decisions/DR-0027-blank.png) |

The settings picture is the reference image from the real screen code, enlarged. The blank one is drawn.

The monitoring screen never goes blank today, because of #8. This change does not alter that.

## Why this option

- The menu and the UI specification already say 30 minutes, so what the user was told becomes true.
- With one default and one conversion, the menu and the display cannot disagree again.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | The display goes blank within seconds or minutes of choosing a timeout |
| Use 15 minutes as the one default | The display goes blank as early as today. Less wear on the display | The menu would show a different default from today, and the UI specification would change |
| Save the default when none is stored | The menu and display read the same value | Writes to flash with no need, and fixes the default for that coaster for good |
| Also fix #45, a stored timeout that is not an option | Same area of the code | It cannot happen in normal use, and has its own issue and test |

## Consequences

- A coaster where no timeout was ever chosen keeps its display on for 30 minutes instead of 15.
- Stored data does not change. A timeout that is already saved is kept.
- The update protocol, the host tools and dependencies do not change.

## Benefits

- The timeout works as soon as it is chosen, without a restart.
- The marks for both known bugs go, so the tests protect the fix from now on.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The display is on for longer by default, so it wears a little more | Certain where no timeout was chosen, minor. The monitoring screen is already always on | The user can choose a shorter timeout |

## Verification

The marks are removed and the new check is added first, and the tests are seen to fail. Then the code is changed.

| Test | Requirement |
|---|---|
| `chosen_timeout_is_used_at_once` (UT-SET). Its mark for #9 goes, and it is extended from 10 minutes to all five choices | SET-07 |
| `default_timeout_is_the_one_in_the_menu` (UT-SET). Its mark for #13 goes | SET-07 |
| `the_display_stays_on_for_the_timeout_in_the_menu`, with the real screens. Its mark for #13 goes | SET-07 |
| `display_timeout` (SIM-SET). It also checks the chosen timeout **before** the restart. The simulated coaster lets numbers overflow as the released firmware does, so it shows the 88 seconds and not a panic | SET-07, DSP-10 |

**Not tested:** a real coaster. HT-14 in the verification plan will cover it.

## Changes to grounding documents

The verification plan and the UI specification do not change. Applied after approval.

````diff
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
-| DSP-10 | The display shall turn off after a settable period of inactivity and turn on again on user input. | Partial | It does not stay off while monitoring, and new timeout values are applied wrongly. See [#8](https://github.com/paulhampson/smart-coaster-fw/issues/8) and [#9](https://github.com/paulhampson/smart-coaster-fw/issues/9). |
+| DSP-10 | The display shall turn off after a settable period of inactivity and turn on again on user input. | Partial | It does not turn off while monitoring. See [#8](https://github.com/paulhampson/smart-coaster-fw/issues/8). |
-| SET-07 | The user shall be able to set the display timeout to 5, 10, 15, 30 or 60 minutes. | Partial | The value is saved, but it is wrong until restart. When unset, the menu shows 30 min but 15 min is used. See [#9](https://github.com/paulhampson/smart-coaster-fw/issues/9) and [#13](https://github.com/paulhampson/smart-coaster-fw/issues/13). |
+| SET-07 | The user shall be able to set the display timeout to 5, 10, 15, 30 or 60 minutes. | Implemented | `settings_menu/display_options.rs` |
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
-| 7 | `DisplayTimeoutMinutes` | u8 | Display | 30 in the menu, but 15 is used ([#13](https://github.com/paulhampson/smart-coaster-fw/issues/13)) |
+| 7 | `DisplayTimeoutMinutes` | u8 | Display | 30 |
````
