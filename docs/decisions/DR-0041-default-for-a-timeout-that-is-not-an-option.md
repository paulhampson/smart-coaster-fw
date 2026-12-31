# DR-0041: Use 30 minutes for a stored display timeout that is not an option

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | SET-07 and DSP-10, whose statuses do not change |
| **Related** | Fixes [#45](https://github.com/paulhampson/smart-coaster-fw/issues/45). Follows [DR-0027](DR-0027-display-timeout-value-and-default.md), which left it for later |

## Context

The user can choose a display timeout of 5, 10, 15, 30 or 60 minutes. If any other number is stored, the menu and the
display each do something different, and neither uses the default of 30 minutes:

- **The menu** shows 60 minutes, because it falls back to a fixed position in the list.
- **The display** uses the stored number as it is. With 0, it goes blank at once, so the user cannot see the menu to
  correct it.

No way to reach this in normal use is known, because the menu stores only its own options. It could come from a firmware
version with other options, or from damaged data.

Both faults have been reproduced on a computer. Neither has been tried on a coaster. A test already shows the one in the
menu, marked as an expected failure.

## Decision

A stored number that is not an option counts as the default, `DisplayTimeoutOptions::DEFAULT`, in both the menu and the
display.

```mermaid
flowchart LR
    a["Stored number<br/>of minutes"] --> b{"Is it an<br/>option?"}
    b -- yes --> c["That option"]
    b -- no --> d["The default,<br/>30 minutes"]
    c --> e["Shown in the menu, and<br/>used by the display"]
    d --> e
```

- `minutes_to_option_index` finds the position of the default in the list, instead of using position 4.
- The display gets its timeout through that same function, so it always uses what the menu shows.
- The stored number is not changed. It is replaced when the user next chooses a timeout.

## User interface

No screen has a new design. The menu shows another option, and the display goes blank at another time. The pictures come
from the real screen code, enlarged, the one on the right with a trial version of this change.

| Stored | Now | After |
|---|---|---|
| 7 or 255 | ![Display timeout, 60 min](../images/decisions/DR-0041-before.png) | ![Display timeout, 30 min](../images/decisions/DR-0041-after.png) |
| 0 | ![Blank](../images/decisions/DR-0041-before-0.png) | ![Display timeout, 30 min](../images/decisions/DR-0041-after.png) |

**When the display goes blank** after the last activity:

| Stored | Now | After |
|---|---|---|
| 0 | At once | 30 min |
| 7 | 7 min | 30 min |
| 255 | 255 min | 30 min |
| 5, 10, 15, 30 or 60 | As stored | As stored |

The LEDs, the web page and the command-line tool do not change.

## Why this option

- The menu shows the timeout that is really used, whatever is stored.
- The display can always be read, so the user can correct the setting.
- A missing setting already gives 30 minutes. A wrong one now gives the same.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work. It cannot happen in normal use | The menu can show a wrong timeout, and a stored 0 leaves the display blank |
| Correct only the menu | Smallest change, and enough for the existing test | The menu would show 30 minutes while the display used another time |
| Use the nearest option | Closer to what was stored. The brightness settings do this | A damaged number has no meaning to be close to. 255 would keep the display on for 60 minutes, and 0 would give 5 |
| Store the default when a wrong number is found | The stored data becomes right | Writes to flash with no need, and loses a number that another firmware version may understand |

## Consequences

- `display_options.rs` and `display.rs` in `smartcoaster-core` change. No other source file does.
- The stored format and existing settings do not change.
- Dependencies, the update protocol and the host tools do not change.
- If a later version offers another timeout and the user goes back to this one, the display uses 30 minutes. The menu
  shows that.

## Benefits

- The menu and the display cannot disagree about the timeout.
- The mark for a known bug goes, so the test protects the fix from now on.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A coaster with such a number stored changes its timeout after the update | Very unlikely, minor | The menu shows the timeout, and the user can choose another |

## Verification

These fail today, and pass with the trial version:

| Test | Requirement |
|---|---|
| `other_timeouts_are_shown_as_the_default` (UT-SET). Its mark for #45 goes, with the check that only served the mark | SET-07 |
| `other_stored_timeouts_are_used_as_the_default` (UT-SET), new. With 0, 7 and 255 stored, the display goes blank after 30 minutes, and the stored number stays | SET-07, DSP-10 |

The existing tests check that the five options still work.

**Not tested:** a real coaster. Its firmware has no way to store such a number yet.

## Changes to grounding documents

The requirements do not change. Nor does the verification plan, which already says that UT-SET checks corrupt values.

**Architecture**, section 6.2:

```diff
-| 7 | `DisplayTimeoutMinutes` | u8 | Display | 30 |
+| 7 | `DisplayTimeoutMinutes` | u8 | Display | 30. Also used for a number that is not an option |
```

**UI specification**, section 2.3:

```diff
 - The display goes blank after a period with no activity (DSP-10). The user can choose 5, 10, 15, 30 or 60 minutes.
+  If any other number is stored, 30 minutes is shown and used.
```
