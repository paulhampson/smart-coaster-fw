# Smart Coaster Roadmap

**Status: Proposed.** It waits for approval of [DR-0066](decisions/DR-0066-feature-roadmap.md), which has the exact
changes to the requirements. Based on `main` at `ea8d594`, and on an interview with Paul Hampson on 2027-01-01.

This says what is built in which order, and why. It does not design the features. Each one still gets its own decision
record, with pictures of any UI change, before it is built.

## 1. Summary

There is one theme for each release. A release goes out when its theme is finished, not on a fixed date.

```mermaid
flowchart TD
    r1["<b>Release 1: Totals you can trust</b><br/>corrections, large drinks, absent vessel,<br/>release gate"]
    r2["<b>Release 2: Better nudging</b><br/>reminder, missing vessel,<br/>quiet time, celebration"]
    r3["<b>Release 3: Make it yours</b><br/>colours, thresholds, time zone,<br/>scale mode, factory reset"]
    r4["<b>Release 4: See your progress</b><br/>flight path, daily bars, streaks"]
    r5["<b>Release 5: Connected</b><br/>web dashboard, settings over USB,<br/>Home Assistant"]
    r6["<b>Release 6: Extras</b><br/>custom screens, Pomodoro,<br/>learned threshold"]
    r1 --> r2 --> r3 --> r4 --> r5 --> r6
```

The order of releases 1 to 6 follows these reasons:

| Order | Reason | From |
|---|---|---|
| Totals first | Reminders, graphs and exports are only as good as the figures behind them | Interview |
| Nudging second | It is the most visible change, and needs nothing from later releases | Proposed |
| Time zones before graphs and USB | They may change how times are stored in the log ([OI-0021](OPEN_ITEMS.md)). It is best to settle that before daily summaries and exports depend on it | Dependency |
| Graphs before USB | The dashboard can use the daily summaries made for the graphs | Dependency |
| Custom screens after USB | They are laid out on the web page | Interview |

## 2. What the interview decided

| Topic | Decision |
|---|---|
| Audience | The household, other makers and non-technical users all matter |
| Hardware | Firmware only. No new PCB or enclosure in this roadmap |
| Next release | After a first set of features, and after the release gate (SYS-12) works |
| Large drink | Ask, then count. If there is no answer, it is counted after a time limit. The threshold is a setting now, and may be learned from history later |
| Manual correction | From the monitoring screen. **A short press opens it, and holding the button opens the settings** |
| Absent vessel | After a time that the user can set, the next vessel counts as a new one |
| Back on target | Replaced by a change to today's target only |
| Start of the day | The user chooses: midnight, a set time for rates only, or a set time for rates and the daily reset |
| Daily target time of 00:00 | Means the end of the day (settles [OI-0020](OPEN_ITEMS.md)) |
| Maximum target | Nice to have |
| Reminder | The user chooses when it comes (off, always, only when behind), what ends it (a drink, a drink or a press, by itself), and the snooze and alert times |
| Missing vessel | The LEDs get stronger in steps |
| Quiet time | Optional. Turns off the LEDs, the reminders and the display |
| Celebration | The user chooses: screen and LEDs once, screen only, or LEDs until midnight |
| LED settings | No-motion patterns, a switch for each signal, thresholds and colours |
| Time zones | An offset and a daylight saving rule on the coaster. Full time zone strings once USB works |
| Graphs | Flight path, daily bars and streaks first. Hourly bars later |
| USB | Live web dashboard with saved history, settings and clock, and Home Assistant through an MQTT bridge |
| New idea | A plain weighing scale with tare, units and a pouring timer. Drinks are not counted in it |
| Extras | Pomodoro linked to drinking, and custom screens. The visual alarm was not chosen |

## 3. Releases

Sizes compare the work with each other: **S** is a setting or small fix, **M** is one new screen or behaviour, and **L**
changes several parts or stored data.

### Release 1: Totals you can trust

**Goal:** the user can believe today's total, and can correct it in a few seconds.

| Work | IDs | Size |
|---|---|---|
| **Fix first** | | |
| Merge the input fix ([#80](https://github.com/paulhampson/smart-coaster-fw/pull/80)). Holding the button depends on it | SET-01 | S |
| First input only wakes the display ([#18](https://github.com/paulhampson/smart-coaster-fw/issues/18)), and input wakes it on every screen | DSP-10 | S |
| False scale readings ([#126](https://github.com/paulhampson/smart-coaster-fw/issues/126)) and missed vessels ([OI-0019](OPEN_ITEMS.md)) | | M |
| Start with a blocked clock chip ([#119](https://github.com/paulhampson/smart-coaster-fw/issues/119)) | | S |
| Recover from a scale error everywhere | WGH-06 | M |
| **Features** | | |
| Short press for corrections, hold for settings | SET-02, SET-16 | M |
| Add to or subtract from today's total | MON-10 | M |
| Ask about a large drink, with a threshold | MON-11, MON-12 | L |
| New vessel after a long absence | MON-13, MON-14 | M |
| Calibration can be cancelled, and never counts as a drink | WGH-07, WGH-08 | S |
| Change today's target only | TGT-10 | M |
| 00:00 means the end of the day | TGT-04 | S |
| **Can move to release 2** | | |
| Start of the day | TGT-08 | L |
| Hold to clear the history, and leave the menu after a time | SET-11, SET-13 | S |
| **Release gate** | | |
| The other on-target tests, the report and the publish workflow | SYS-12 | L |

**Points for design**

- **Today's target covers all three cases from the interview.** Daily mode already works out the pace again every minute
  from what is left. So lowering or raising today's target is enough. For a coaster that was off, it can suggest a target
  based on the hours left.
- **Pausing** the drink count is built once, for calibration. Scale mode uses it in release 3.
- **Subtracting** works with the way the day's total is restored from the log. The last-hour figure could go below 0,
  and needs a rule ([OI-0024](OPEN_ITEMS.md)).

### Release 2: Better nudging

**Goal:** the coaster gets attention when it helps, and is quiet when it does not.

| Work | IDs | Size |
|---|---|---|
| One order of priority for all LED signals | LED-13 | M |
| New menu groups, and the menu builder | SET-03, SYS-07 | M |
| Drink reminder with its settings | LED-04 | L |
| Missing vessel, in steps | LED-05, LED-07 | M |
| Quiet time | TIM-08 | M |
| Celebration | DSP-11 | M |
| Switch for the off-target signal, and patterns without motion | LED-08, LED-09 | M |
| Cup icon in the status bar | DSP-14 | S |
| Smooth change between patterns | LED-12 | S |

**Points for design**

- **The priority comes first.** An error, a question, a reminder, a missing vessel, a celebration and the progress colours
  can all want the ring at once.
- **The menu must be regrouped.** `Device & System` has 12 items today, and this release adds about 12 settings. Five
  rows fit on the screen.
- **No-motion patterns belong here,** so that each new pattern is designed with a still version.

### Release 3: Make it yours

**Goal:** the coaster suits the person, the place and the vessel, and can be handed on.

| Work | IDs | Size |
|---|---|---|
| Time zone as an offset and a daylight saving rule | TIM-03, TIM-04 | L |
| Time format | TIM-05 | S |
| LED thresholds and colours | LED-10, LED-11 | M |
| Scale mode with tare and units | WGH-09, WGH-10 | M |
| Pouring timer | WGH-11 | S |
| Maximum target | TGT-07 | M |
| Factory reset | SET-14 | M |

**Points for design**

- **Time zones come first in this release,** with the decision on UTC in the log ([OI-0021](OPEN_ITEMS.md)). Old entries
  hold local time and must still be read.
- **Colours** should include a set for people who cannot tell red from green.
- **Factory reset** must say what it does with the calibration, the history and the clock. It must follow the rule on
  planned resets ([OI-0017](OPEN_ITEMS.md)).

### Release 4: See your progress

**Goal:** the user can see today against the plan, and the past weeks, on the coaster.

| Work | IDs | Size |
|---|---|---|
| A stored summary of each day | NVM-12 | L |
| Log requests without polling, and a partition object for the log | NVM-06, NVM-07 | M |
| Flight path | DSP-12 | M |
| Daily bars for 7 or 28 days | DSP-15 | M |
| Streaks for daily and hourly targets | TGT-09 | M |
| Storage status | NVM-09 | S |
| Hourly bars, if there is room | DSP-13 | M |

**Points for design**

- **The summary is the key part.** A full log takes about 6 seconds to read and holds about 28 days. A small summary for
  each day makes the bars quick, and lets a streak be longer than the log.
- Streaks need rules for days with no data and for changed targets ([OI-0026](OPEN_ITEMS.md)).

### Release 5: Connected

**Goal:** a computer can show, save and set what the coaster knows.

| Work | IDs | Size |
|---|---|---|
| USB in the released application, with a versioned protocol | NVM-11 | L |
| A different USB serial number for each coaster | BOOT-08 | S |
| Settings and clock over USB | NVM-13, HOST-09 | M |
| Full time zone strings | TIM-09 | M |
| Live dashboard | HOST-10 | L |
| History for the dashboard, and saved as a file | NVM-10 | M |
| Bridge to MQTT, with Home Assistant discovery | HOST-11 | L |

This is the largest release. It can go out in two parts: the dashboard and settings first, then the bridge.

**Points for design**

- **Only one program can normally use a serial port.** The dashboard and the bridge would compete for the coaster
  ([OI-0027](OPEN_ITEMS.md)).
- **The clock:** correcting it near midnight must not lose drinks ([OI-0022](OPEN_ITEMS.md)).
- **Dependencies:** MQTT, charts and time zone parsing will probably need new libraries, each with a review.
- The test image already has a plan for its test commands beside these features
  ([DR-0025](decisions/DR-0025-usb-test-image.md)).

### Release 6: Extras

| Work | IDs | Size |
|---|---|---|
| Custom screens, laid out on the web page | DSP-16 | L |
| Pomodoro with a drink at each break | TIM-07 | M |
| Large-drink threshold learned from history | MON-16 | M |

Look at this release again after release 4. Use will show whether these are still wanted.

### Not in the roadmap

| IDs | Reason |
|---|---|
| MON-15 | Replaced by TGT-10 |
| LED-06 | Replaced by quiet time, TIM-08 |
| TIM-06 | Not chosen. It stays Proposed |
| HW-01, HW-02 | Need an enclosure change. They stay Planned |
| HW-03 to HW-06 | Need new hardware or work on battery support. They stay Deferred |

## 4. Work beside the releases

| Work | When |
|---|---|
| Dependencies that are unsound, unmaintained or yanked ([OI-0007](OPEN_ITEMS.md)) | Before release 1 |
| Subtraction that relies on wrapping ([OI-0008, OI-0009](OPEN_ITEMS.md)) | In release 1, as the same screens change |
| `clippy` findings ([OI-0006](OPEN_ITEMS.md)) | Whenever a file is changed for another reason |
| On-target tests for new features | In the same release as the feature, as the gate needs them |

## 5. Risks

| Risk | Effect | Proposal |
|---|---|---|
| **The release gate holds up release 1.** Of 28 on-target tests, 1 is built. Decision records for 7 more wait for approval in draft pull requests. The plan also wants 5 clean runs of the whole suite | Users stay on v2026.1.0, from February 2026, without the fixes since | Check progress when the release 1 features are finished. If the gate is not close, decide again whether to release with the manual checks |
| **Short press and hold change places.** | Everyone who knows the coaster gets the wrong screen at first | Show a hint on the correction screen, and a bar while the button is held. Say it first in the release notes |
| **The enclosure may touch the drink pad** (HW-02) | Totals could be wrong whatever the firmware does | Check this by hand early in release 1. If it is real, a small enclosure fix may be worth more than new firmware |
| **Too many settings** | The coaster gets harder for non-technical users | Every setting has a good default, and new behaviour that could annoy starts as off |
| **Old bootloaders stay** | Updates over USB replace only the application. Bootloader changes, such as its part of BOOT-08, reach only new coasters or those updated with a debug probe | No feature may depend on a new bootloader |
| **Stored data changes** in releases 3 and 4 | History could be lost, or not be readable after going back to older firmware | A plan for old data in each decision record, and tests with real old data |

## 6. Questions for later

These do not hold up approval of the roadmap. The decision record of each feature settles them.

| Question | Settle in | Item |
|---|---|---|
| How does a subtraction change the last-hour figure? | Release 1 | [OI-0024](OPEN_ITEMS.md) |
| What happens to an unanswered large drink at midnight, at a power cut, or when the next vessel comes? | Release 1 | [OI-0025](OPEN_ITEMS.md) |
| Is "new vessel after a long absence" on or off at first? On changes what existing users see | Release 1 | |
| Does lifting a vessel light the display in quiet time? | Release 2 | |
| Do errors light the LEDs in quiet time? | Release 2 | |
| What counts for a streak? | Release 4 | [OI-0026](OPEN_ITEMS.md) |
| How do the dashboard and the bridge share the coaster? | Release 5 | [OI-0027](OPEN_ITEMS.md) |

## 7. First steps after approval

1. Update the requirements as [DR-0066](decisions/DR-0066-feature-roadmap.md) says.
2. Merge [#80](https://github.com/paulhampson/smart-coaster-fw/pull/80), and decide on the records for on-target tests ([#124](https://github.com/paulhampson/smart-coaster-fw/pull/124),
   [#125](https://github.com/paulhampson/smart-coaster-fw/pull/125)).
3. Check by hand whether the enclosure touches the drink pad.
4. Write the decision record for short press and hold, as the corrections need it.
5. Carry on with the release gate beside the features.
