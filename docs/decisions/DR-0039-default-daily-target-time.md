# DR-0039: Use 21:00 as the daily target time until one is set

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-31 |
| **Approved by** | |
| **Requirements** | TGT-03 and TGT-04, whose statuses do not change |
| **Related** | Fixes [#17](https://github.com/paulhampson/smart-coaster-fw/issues/17). Settles OI-0001 and adds OI-0020 in [open items](../OPEN_ITEMS.md). Follows [DR-0009](DR-0009-drink-calculations.md) |

## Context

In daily mode, the coaster spreads what is left of the target over the hours until the daily target time. Until the user
sets that time, it is 00:00, which has always passed. The coaster then uses its shortest time, 1 hour, all day:

- "Drink N ml to stay on track" shows everything that is left of the daily target, from the first minute of the day.
- The LEDs turn red when more than 200 ml is left.

This happens to anyone who sets a daily target but no target time. It has been reproduced on a computer, not on a coaster.

**After the target time,** the same rule applies until midnight: all that is left is due now. OI-0001 asks whether that is
intended. With a default time, more users will see it, because it then happens every evening on a coaster with no saved
time.

## Decision

- **Default:** when no target time is stored, use 21:00. The drink monitor and the Daily Target Time screen take it from
  one constant, so they cannot disagree.
- **After the target time:** no change. All that is left stays due until midnight, and OI-0001 is closed with that
  answer. The developer is asked about this separately. If the answer is different, this record is corrected before it is
  approved.

```mermaid
flowchart LR
    a{"Target time<br/>stored?"} -- yes --> b["Stored time"]
    a -- no --> c["21:00"]
    b --> d["Drink monitor"]
    b --> e["Daily Target Time<br/>screen"]
    c --> d
    c --> e
```

The default is not written to flash. A stored time is used as it is, also if it is 00:00.

## User interface

No screen has a new design. The numbers on them change, on a coaster with no stored target time. The screenshots come from
the simulated coaster, the ones on the right with a trial version of this change.

**Monitoring at 10:00,** with a daily target of 2000 ml and nothing drunk yet. These are layouts 2 to 5. Layout 1 does not
change.

| Now | After |
|---|---|
| ![A target of 2000 ml an hour, and 2000 ml to drink](../images/decisions/DR-0039-before.png) | ![A target of 182 ml an hour, and 182 ml to drink](../images/decisions/DR-0039-after.png) |

**LED ring,** at the same moment. These are drawings, not photographs. The colours and their limits do not change.

| Now: red, 2000 ml behind, 0.75 turns a second | After: amber, 182 ml an hour behind, 0.25 turns a second |
|---|---|
| ![Red ring](../images/decisions/DR-0039-leds-before.png) | ![Amber ring](../images/decisions/DR-0039-leds-after.png) |

**Daily Target Time screen,** opened for the first time.

| Now | After |
|---|---|
| ![00:00](../images/decisions/DR-0039-time-before.png) | ![21:00](../images/decisions/DR-0039-time-after.png) |

**At 21:30, after the target time,** with nothing drunk. This is the same now and after, with red LEDs:

![Drink 2000 ml to stay on track](../images/decisions/DR-0039-after-target-time.png)

The web page and the command-line tool do not change.

## Why this option

- The daily target works sensibly as soon as it is set, with nothing more for the user to do.
- 21:00 leaves time to drink through the evening, and a few hours before most people sleep. The issue suggests it too.
- The time screen shows the time that is really used, so the user can see it and change it.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | The amount to drink and the LEDs are of no use until the user finds the second setting |
| Ask for a time when a daily target is first set | The time suits the user | A new step and new behaviour in the menu. Coasters that already have a target would still need a default |
| Another default, such as 20:00 or 22:00 | 20:00 leaves longer before bed. 22:00 asks for less each hour | Nothing shows that either suits more people. It is one constant, and easy to change |
| Treat 00:00 as the end of the day, and keep it as the default | Also helps users who saved 00:00 | Spreads drinking up to midnight, which is late as a default. It also changes what a saved time means (OI-0020) |
| After the target time, ask for nothing more until midnight | No request for a lot of water late in the evening | A missed target would look like a met one: "Drink 0 ml" and green LEDs |
| After the target time, keep the last hourly rate | A smaller request in the evening | The rate no longer reaches the target, so "on track" would not be true |

## Consequences

- In `smartcoaster-core`, the new constant is in `storage/settings/mod.rs`. `drink_monitoring.rs` and `hmi/display.rs` use
  it. No other firmware source file changes.
- **Coasters in use** with no stored target time change from 00:00 to 21:00 with the update. A stored time is kept.
- The stored format does not change. New log records hold 21:00 instead of 00:00 when no time is stored. Nothing reads
  that field back.
- Dependencies, the update protocol and the host tools do not change.

## Benefits

- The amount to drink, the target rate and the LEDs mean something from the first day.
- The time on the screen is always the time in use.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| 21:00 does not suit the user, for example one who works nights | Likely for some, minor | The user can set another time, as today |
| A user who saved 00:00, perhaps by pressing Save on the first screen, still has the old problem | Possible, moderate | They can set another time. OI-0020 asks whether 00:00 should mean the end of the day |
| After 21:00 the coaster asks for all that is left, which can be a lot to drink late in the evening | Likely on days when the target is missed, moderate | It already does this now, all day. The developer decides, through OI-0001 |

## Verification

These fail today. With the trial version, the first test passes once its mark is removed:

- **UT-SET** (TGT-03, TGT-04): `whole_target_is_not_due_in_the_morning` loses its expected-failure mark for #17. It also
  gets a check of the exact rate at 10:00, which is 2000 ml over 11 hours.
- **SIM-SET** (TGT-03): `daily_target` sets 20:30 on the time screen of a new coaster. It now starts from 21:00, not 00:00,
  so it turns the hour back by 1 instead of forward by 20.
- **Simulated coaster, test commands:** `status_gives_the_state_of_monitoring` expects all 1850 ml in the next hour, because no target time is set.
  It now expects 1850 ml over the 13 hours until 21:00.

The last two tests record today's default, so approving this record also approves these changes to them. All other unit,
component and simulated coaster tests pass with the trial version. The soak test was not run with it.

`hours_left_is_at_least_one` already checks the time from the target time until midnight. Only its comment about OI-0001
changes.

**On a coaster:** the bench can flash the firmware, but nothing there can set the clock or operate the coaster yet. HT-05
and HT-10 will test the target and its time on a coaster.

## Changes to grounding documents

**Requirements**, section 3:

```diff
-| TGT-03 | The user shall be able to set the time by which the daily target should be reached. | Implemented | `settings_screens/set_time.rs` |
-| TGT-04 | In daily mode, the required hourly rate shall be the remaining target divided by the hours left, with a minimum of 1 hour. | Implemented | `drink_monitoring.rs` |
+| TGT-03 | The user shall be able to set the time by which the daily target should be reached. Until it is set, it shall be 21:00. | Implemented | `settings_screens/set_time.rs`, `CORE/storage/settings/mod.rs` |
+| TGT-04 | In daily mode, the required hourly rate shall be the remaining target divided by the hours left, with a minimum of 1 hour. The minimum also applies from the target time until midnight. | Implemented | `drink_monitoring.rs` |
```

**Architecture**, section 6.2:

```diff
-| 8 | `MonitoringDailyTargetTime` | Time | Drink monitor | 00:00 ([#17](https://github.com/paulhampson/smart-coaster-fw/issues/17)) |
+| 8 | `MonitoringDailyTargetTime` | Time | Drink monitor | 21:00 |
```

**UI specification**, section 6.1:

```diff
-| | Daily Target Time | Action | Time screen (7.2) | 00:00 |
+| | Daily Target Time | Action | Time screen (7.2) | 21:00 |
```

**Verification plan:** none.

**Open items:** OI-0001 is closed with the answer. New item:

> OI-0020: A saved daily target time of 00:00 has always passed, so the whole target is due all day. Should 00:00 mean the
> end of the day instead?
