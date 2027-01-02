# DR-0073: Keep the drink monitor reading its messages at all times

| | |
|---|---|
| **Status** | Accepted by the project owner on 2027-01-02, relayed by the coordinator (decision 0049) |
| **Date proposed** | 2027-01-02 |
| **Approved by** | Paul Hampson, 2027-01-02. The developer also reviews the code change once it is written |
| **Follow-up** | [Follow-up 1](#follow-up-1-read-the-settings-again-when-changes-were-missed): Accepted by the project owner on 2027-01-02, relayed by the coordinator (decision 0049) |
| **Requirements** | SET-04, BOOT-09 and MON-09, whose statuses do not change |
| **Related** | Fixes [#128](https://github.com/paulhampson/smart-coaster-fw/issues/128). Follows [DR-0037](DR-0037-keep-reading-messages-after-a-scale-error.md), [DR-0046](DR-0046-restore-the-whole-days-total.md), and amendment 2 of [DR-0064](DR-0064-release-image-tests.md) |

## Context

Just after a start, turns of the encoder and presses of the button can be lost. The application channel has room for 20
messages, and each message stays until every task has read it. The drink monitor reads none while it waits for a steady
weight. Each input is a message, so a quick user fills the channel. The application manager then drops further input.

| When the drink monitor waits for a steady weight | How long it reads no messages |
|---|---|
| At the first start, when the noise of the scale is measured first | About 2.5 s |
| At any other start | About 1.2 s |
| At any time, while the weight on the coaster keeps changing | Until it is steady |

The first two rows were measured on a coaster for DR-0064. The third was found on a computer while this record was
written: with the weight never steady, only the first 20 or so of 40 inputs got through, at the start and also later. It
has not been tried on a coaster.

This is the third fix for the same cause. DR-0037 and DR-0046 each made one of the drink monitor's waits read messages.

## Decision

The drink monitor's task runs two loops side by side. One does nothing but read the application channel. The other does
all the work, and may wait for anything.

```mermaid
flowchart LR
    ch["Application channel"] --> read["Reading loop:<br/>never waits for<br/>anything else"]
    read -- "only these two" --> req["Requests kept:<br/>clear the log,<br/>send the figures"]
    req --> work["Working loop:<br/>scale, log, settings,<br/>drinks and totals"]
    subgraph task["drink_monitor_task"]
        read
        req
        work
    end
```

- **Two messages matter** to the drink monitor: the request to clear the log, and the monitoring screen opening. The
  reading loop keeps these as requests, and drops all others, as the drink monitor does today.
- **A request waits** until the working loop is free. The same request twice counts once. Neither result changes by
  doing it twice.
- **At the start,** a request to clear the log is carried out as soon as the day's total has been read, as today. If the
  monitoring screen opened during the start, no extra update is needed, because the start ends with one.
- **Changed settings** have a channel of their own and are read as today. The drink monitor now subscribes to it just
  before it first reads the settings, not just after, so that a change in between is not missed.
- **The requests belong to one task.** They are two `Signal`s inside the drink monitor, and no other task can see them.
  That keeps to section 5 of the architecture.
- **RT-03 no longer waits 4 s** before it opens the menu.

Input from before the wait screen appears is still ignored on purpose, as now.

## User interface

No screen, LED pattern, web page or tool output changes. Input that was ignored now does what
[the UI specification](../UI_SPECIFICATION.md) already says it does, so that document does not change either.

## Why this option

- It removes the cause in one place. A wait added to the drink monitor later cannot bring the bug back.
- It is simpler to follow. The special handling of messages that DR-0046 added to the reading of the log goes away.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No risk to drink counting | Input is lost at a normal speed, and RT-03 keeps its wait |
| Read messages only during the first wait for a steady weight | Smallest change, and enough for the steps in the issue | Input would still be lost while the weight keeps changing later. It would be the third special case |
| Make the channel longer | One number to change | It fills up too, only later. DR-0028 and DR-0046 turned it down for the same reason |
| Wait for room in the channel instead of dropping input | No input is lost | The screen would freeze until the weight is steady, and then catch up all at once |
| Do not send input to the drink monitor | It would not fill up with input | It needs another channel, or a change to what every task reads. Other messages would still fill this one |

## Consequences

- **Code:** `drink_monitoring.rs` changes in how it receives messages. How it weighs, counts, and works out totals and
  targets does not change.
- **Scale readings:** other messages, such as input or the weights in test mode, no longer interrupt the drink monitor
  while it watches the scale.
- **Documents:** the architecture and the verification plan, as below.
- **Stored data, update protocol, dependencies:** no change.

## Benefits

- The menus can be used as soon as the wait screen appears, and while someone handles the vessel.
- RT-03 checks this on the release files, and is 4 s shorter.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A request is lost or carried out at the wrong moment | Unlikely, moderate: the log would not be cleared, or figures would be late | The tests below clear the log during the start. Existing tests clear it while old records are moved and while it is in use |
| The drink monitor behaves differently on a coaster | Unlikely, moderate | The on-target tests, which include a drink cycle, run on the test coaster |
| Another task stops reading the channel, with the same result | Unlikely, moderate | Not covered here. The display and LED tasks read it in their main loops |
| The firmware gets larger | Certain, very small | `cargo xtask size` checks it |

## Verification

These tests are written first and must fail on the code of today. Trial versions of the first three did, and passed with
a trial of this change.

| Test | What it shows | Requirements |
|---|---|---|
| CT-MON, new | 40 inputs are read while the weight is never steady, from the start. With a request to clear the log among them, the totals are 0 afterwards. Without it, they are restored | SET-04, SET-10 |
| CT-MON, new | The same later on. A drink after that is still counted | SET-04, MON-09 |
| SIM-SET, new | The steps of the issue on a new simulated coaster: update mode is chosen in the menu as soon as the wait screen appears | BOOT-09, SET-04 |
| The tests of the on-target program | RT-03 fails on a pretend coaster that loses input just after the start | None: it checks the test program |

**Existing tests that change,** which needs approval with this record:

| Test | Change | Why |
|---|---|---|
| `update_mode_passes_when_input_is_lost_just_after_the_start` | It now expects RT-03 to fail, and its name says so | It was written for the 4 s wait |
| `a_vessel_lifted_as_a_message_arrives_is_noticed` | It sends "the monitoring screen has opened" instead of a turn of the encoder | A turn no longer interrupts the drink monitor, so the test would pass without checking anything |
| `each_scale_error_is_sent_once` | A comment goes. The checks stay the same | It says that each message makes the drink monitor read the scale |

**On a coaster,** through bench jobs: RT-03 on its own, twice, with release builds and erased settings. That is how it
failed before the wait was added. Also HT-01 to HT-04 with the test image.

## Changes to grounding documents

**ARCHITECTURE.md**, section 7.5:

```diff
-When the scale fails, the drink monitor sends the error once. It must not stop reading its messages, because a full
-`APP_CHANNEL` stops the button and encoder. So it returns to its main loop and keeps trying the scale:
+A full `APP_CHANNEL` stops the button and encoder, so the drink monitor must read it at all times. Its task therefore runs
+two loops side by side. One only reads the channel, and remembers two requests: to clear the log, and to send the figures
+again because the monitoring screen has opened. The other does all the work, and may wait for the scale, the log or
+another task. It carries out a request when it is next free. The same request twice counts once.
+
+When the scale fails, the drink monitor sends the error once. It returns to its main loop and keeps trying the scale:

-seconds. It keeps reading its messages in that time, because a full `APP_CHANNEL` stops the button and encoder. A request
-to clear the log, and changed settings, are dealt with when the wait is over.
+seconds. A request to clear the log, and changed settings, are dealt with when the wait is over.
```

**VERIFICATION_PLAN.md**, sections 3.3 and 3.5, and the table of requirements:

```diff
-| CT-MON | Drink monitor | Place, lift, drink, refill; changes just under and over 10 g; unstable readings; a vessel moved while messages arrive; the scale failing at start-up, while a weight settles, at rest and during a whole drink; totals and last-hour figure restored after a restart, also with damaged entries in the log; midnight while the vessel is on or off, and a drink just after it; target changes while running, also while the log is cleared; every message it sends is also drained slowly, to show that a slow reader cannot stop it |
+| CT-MON | Drink monitor | Place, lift, drink, refill; changes just under and over 10 g; unstable readings; messages read while the weight is unsteady, also from the start; a vessel moved while messages arrive; the scale failing at start-up, while a weight settles, at rest and during a whole drink; totals and last-hour figure restored after a restart, also with damaged entries in the log; midnight while the vessel is on or off, and a drink just after it; target changes while running, also while the log is cleared; every message it sends is also drained slowly, to show that a slow reader cannot stop it |

-| SIM-SET | Change every setting through the menu, restart, and check each is kept and used; take a drink with the settings or Test Mode open; leave the settings while the weight is unsteady; start update mode through the menu; wake the display with each input, on each kind of screen |
+| SIM-SET | Change every setting through the menu, restart, and check each is kept and used; take a drink with the settings or Test Mode open; leave the settings while the weight is unsteady; start update mode through the menu, also just after the first start; wake the display with each input, on each kind of screen |

-| SET-04 | UI-MENU, SIM-SET | HT-09 |
+| SET-04 | CT-MON, UI-MENU, SIM-SET | HT-09 |
```

REQUIREMENTS.md and UI_SPECIFICATION.md do not change.

## Follow-up 1: Read the settings again when changes were missed

*Status: Accepted by the project owner on 2027-01-02, relayed by the coordinator (decision 0049).*

**What was found.** A review of the code found that this change makes an old weakness easier to meet. The settings channel
has room for 10 changes, and the drink monitor does not read it while it waits for a steady weight. The oldest change is
dropped when it is full. Before, input stopped getting through at about that time, so a user could hardly make so many
changes. Now they can: a new target, then 10 more changes while the weight is unsteady, and the coaster keeps the old
target until a restart. The menu shows the new one. New tests on a computer confirm it for the daily target, the target
time, the target type and the limit of the empty coaster.

**Decision.** When the drink monitor has missed changes, it reads all its settings again from the store, and drops the
changes still waiting. It already does this at the start. The store always has the newest values.

**User interface.** None. The new target is used, as the menu shows.

| Alternative | Why it was not adopted |
|---|---|
| Do nothing | The wrong target is shown and used, and nothing tells the user |
| A longer settings channel | It fills up too, only later |
| Read the settings channel in the reading loop too | It would need a place to keep each setting, and the store already is one |

**Risk.** Unlikely, minor: reading the settings again also writes one more entry to the log, without a drink, as after any
change of a target.

**Test first.** Two CT-MON tests, which failed before the change: 15 other changes follow a new target or limit while the
weight is unsteady. TGT-01, TGT-05, SET-15.

**Changes to grounding documents**

ARCHITECTURE.md, section 7.6, at the end:

```diff
+- `SETTINGS_CHANNEL` drops its oldest message when it is full. The drink monitor can fall behind, for example while the
+  weight is unsteady. It then reads all its settings again.
```

VERIFICATION_PLAN.md, section 3.3, CT-MON, after "messages read while the weight is unsteady, also from the start;":

```diff
+many settings changed while the weight is unsteady;
```
