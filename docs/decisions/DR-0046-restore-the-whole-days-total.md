# DR-0046: Restore the day's total from the log, and keep at least 28 days in it

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31, with a log of 2 MB. Amendment 1 was rejected. Amendments 2, 3, 4 and 5 are approved. Amendments 6 and 7 are proposed |
| **Requirements** | MON-08, from Partial to Implemented. NVM-04, which gets a minimum of 28 days. MON-05, NVM-02 and NVM-05, whose statuses do not change |
| **Related** | Fixes [#25](https://github.com/paulhampson/smart-coaster-fw/issues/25). Follows [DR-0009](DR-0009-drink-calculations.md) and [DR-0036](DR-0036-start-the-new-day-first.md) |

## Context

The developer read the first version of this record on 2026-12-31 and asked for a larger log as well, to cover several
days. The second version compared sizes and proposed 512 KB. The developer approved it with 2 MB instead. The numbers
below are for 2 MB.

After a restart, the drink monitor adds up the drinks in the log since midnight. The log holds only the last 10 to 11
hours, because the oldest records are overwritten. After a restart in the evening, the morning's drinks are missing from
the total. The target rate, the amount to drink and the LED colour are then wrong too.

This has been reproduced on a computer, in the simulated coaster. It has not been tried on a coaster.

Every record already holds the day's total at the time it was written, but the drink monitor does not read it. Two
things stop us from simply using the total in the newest record:

- **The first record after each restart has a total of 0.** The drink monitor writes it before it restores the total. It
  is always the newest record when the log is read.
- **A record can have the wrong date.** Its time is read when the log is free, which can be after midnight, although its
  total was worked out before midnight. Yesterday's total is then in a record of today.

**The size of the log.** One record a minute fills 32 KB in 10 to 11 hours. There is about 11.9 MB of unused flash just
below the log, so space is not the limit. Two other things are:

- **Reading.** Every minute the coaster looks for the last hour in the log. It takes 5 records at a time, and starts
  again from the oldest record each time. Twice the size takes four times as long.
- **The data on existing coasters.** The storage library cannot simply be given a larger area. This was tried on a
  computer with a full 32 KB log at the end of a 512 KB area: of 1000 records written, the newest 320 could no longer be
  read.

## Assessment of sizes

"At least" is what is left just after the oldest 4 KB have been erased, with a record every minute and 100 more a day
for drinks and changes. The reads were counted on a computer, for finding the last hour in a full log. They have not
been timed on a coaster. "In one pass" uses the storage library's own small cache of sector states.

| Log | Keeps at least | Flash reads each minute, now | Flash reads each minute, in one pass |
|---|---|---|---|
| 32 KB (today) | 0.4 days | 79,000 | 1,400 |
| 152 KB | 2 days | 2,100,000 | 6,600 |
| 256 KB | 3.5 days | 6,100,000 | 11,000 |
| 512 KB | 7 days | 24,600,000 | 22,000 |
| 1 MB | 14 days | Not counted | 44,000 |
| **2 MB** | **28 days** | Not counted | **89,000** |

So a larger log needs the reader to change. With one pass, 2 MB takes about as many reads as 32 KB takes today.

## Decision

1. **Restore the day's total from the totals in the log.**
2. **Make the log 2 MB,** which keeps at least 28 days. Read it in one pass, and move the records of existing coasters.

### 1. The day's total

Go through today's records from the oldest to the newest, as now. After each one, the total is the **larger** of:

- the total so far, plus the drink in the record
- the total in the record

```mermaid
flowchart TB
    subgraph log["Today's records that are still in the log, and the total after each one"]
        a["10:15: drink 0, total 900<br/><b>900</b>"] --> b["14:30: drink 500, total 1400<br/><b>1400</b>"]
        b --> c["19:30: drink 500, total 1900<br/><b>1900</b>"]
        c --> d["21:00, after the restart: drink 0, total 0<br/><b>1900</b>"]
    end
```

The 900 ml in the first record are the drinks that have been overwritten. Today they are lost, and the result is 1000
ml.

**Each record gets the time that its total was worked out,** so that yesterday's total cannot be in a record of today.

### 2. A log of 2 MB

**Place.** The new log goes just below the old one. The settings do not move. No release for the 16 MB flash, which is
v0.2.0 and later, has used this area.

| Start | End | Size | Now | After |
|---|---|---|---|---|
| `0x10DF6000` | `0x10FF6000` | 2 MB | Unused | Consumption log |
| `0x10FF6000` | `0x10FFE000` | 32 KB | Consumption log | Former log, empty |
| `0x10FFE000` | `0x11000000` | 8 KB | Settings | Settings |

**Reading** goes through the log once, from the oldest record to the newest. It lets other tasks run after each 4 KB, so
that the display does not wait for the whole log.

**Clearing** erases one 4 KB sector at a time, and leaves out those that are empty. Interrupts are off while flash is
erased. Erasing 2 MB in one go would stop the LEDs and the input for seconds. This way, each stop covers 4 KB, and not
32 KB as when the log is cleared today.

**Moving the old records.** The storage task does this at start-up, before it handles any request for
the log. The other tasks can use the storage between steps, so that the screen and the LEDs can start:

```mermaid
flowchart TD
    a{"Records in the<br/>former log?"} -- no --> z["Start as usual"]
    a -- yes --> b{"Is the newest of them<br/>in the new log?"}
    b -- yes --> e["Erase the former log"] --> z
    b -- no --> c["Copy them to the new log. Leave out<br/>those that an earlier try copied"] --> e
```

The former log is erased only after everything has been copied. If the power fails at any point, the next start carries
on and no record is lost. If the new log has no records, any sectors in it that are not empty are erased first.

## User interface

No screen has a new design. The numbers on it are right. The screenshots come from the simulated coaster, the ones on
the right with a trial version of part 1. Part 2 does not change them.

**After a restart at 21:00,** with the 32 KB log of today. The user drank 500 ml at 08:30, 400 ml at 09:30, 500 ml at
14:30 and 500 ml at 19:30, which is 1900 ml. The daily target is 2000 ml by 20:00. These are the five layouts, one below
the other.

| Now | After |
|---|---|
| ![A total of 1000 ml, and 1000 ml to drink](../images/decisions/DR-0046-before.png) | ![A total of 1900 ml, and 100 ml to drink](../images/decisions/DR-0046-after.png) |

**LED ring,** at the same moment. These are drawings, not photographs. The colours and their limits do not change.

| Now: red, 1000 ml behind, 0.75 turns a second | After: amber, 100 ml behind, 0.25 turns a second |
|---|---|
| ![Red ring](../images/decisions/DR-0046-leds-before.png) | ![Amber ring](../images/decisions/DR-0046-leds-after.png) |

The settings screens, the web page and the command-line tool do not change. After `[Yes]` in "Clear logged data", the
figures go to 0 at once, as today. Erasing carries on in the background, for an estimated 25 seconds if the log is full.
A setting that is changed in that time is used at once, but saved only after it.

## Why this option

**Total from the records:**

- It uses what is already stored, so it also works for the records that are on coasters now.
- A record with a total that is too low does no harm, whether it is the newest or not.
- A drink whose record could not be written is also restored, from the total in a later record.
- With 28 days in the log, adding up the drinks would give the right total on most days. This rule is still needed on
  the day of the update, when the old log has already lost the morning, and after a failed write.

**2 MB,** which the developer chose:

- It covers four weeks, and each minute costs about as much reading as today.
- It leaves 9.9 MB of flash for other features.
- The size can be raised later, but each change needs another move of the records.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | The total is wrong after an evening restart, and MON-08 stays unmet |
| Use the total in the newest record | Simplest rule, suggested in the issue | That record has a total of 0, see above. Restoring the total before writing it is not enough: older firmware may have left such a record as the newest |
| Restore the total before the first record is written, as well as this change | No more records with a total of 0 | Not needed for the right total, and it changes the order of the start-up messages |
| Only the larger log, without the change to the total | One change less | See "Why this option": two cases stay wrong |
| 512 KB, or 256 KB | Less reading than today, and quicker to clear | Covers 7 or 3.5 days. The developer chose more history |
| 1 MB | Half the reading of 2 MB | Covers 14 days. As above |
| Extend the present log downwards | No second area | The newest records are lost, see above |
| Start with an empty log | No code to move records | The history and the day's total are lost with the update, against NVM-02 |
| Keep the last hour in RAM, and read the log only at start-up | Almost no reading | A larger change to how MON-07 works. Not needed at this size |
| Store the total in a setting of its own | Quick to read | A new stored value, written with every drink. The log already has it |
| Write to the log less often when nothing is drunk | More days in the same space | NVM-03 asks for a record every 60 s, and there is enough space |

## Consequences

- In `smartcoaster-core`, `drink_monitoring.rs`, `calculations.rs`, `log_data.rs` and `historical/accessor.rs` change
  for the total. `storage_manager.rs` and `historical/manager.rs` change for the log.
- `memory_common.x`, the constants in the application's `main.rs`, and those in the simulated coaster get the new
  layout. The bootloader does not use the log area, so existing bootloaders keep working.
- **Stored data:** the format of a record does not change. The records of older firmware are moved once and read in the
  same way. Settings and calibration are not touched. The total is therefore right from the first start after an update,
  if the older firmware had it right.
- **Going back to older firmware:** it keeps its settings, but starts with an empty log and a total of 0. The records in
  the new log stay there. After the next update, the newer ones are added to them.
- `log_data` takes the time as an argument. Two test helpers that call it change to match.
- The test commands `log count` and `log dump` read the log in one pass too. They would be very slow otherwise.
- Dependencies, the update protocol and the host tools do not change.

## Benefits

- The total, the target and the LEDs are right after a restart at any time of the day.
- Four weeks of history are there for features such as NVM-10.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A total that is too high in one record stays until midnight or until the log is cleared | Only from a record with the wrong date. New records cannot have one | See the next row for old records |
| Older firmware wrote yesterday's total in a record of today, just after midnight | Very unlikely: a moment around midnight, on the day of the update only. Minor | Accepted. It is gone the next day |
| The older firmware had already lost drinks in a restart earlier that day | Possible on the day of the update, minor | The larger total is found if a record from before that restart is still in the log |
| The power fails while the records are moved | Unlikely, serious if data were lost | The order above. A test cuts the power at every step |
| The first start after the update takes longer to show the total, while up to 680 records are moved | Certain, once. Minor | To be timed on the coaster. Input and LEDs carry on |
| A read of 2 MB is slower on a coaster than the number of reads suggests | Unlikely, moderate | To be timed on the coaster before release |
| If the date is set back to a day with records, a restart brings back that day's total | Only when the date is set, minor. The same as today | Not part of this change |

## Verification

**Total.** These fail today, and pass with a trial version of part 1:

- **CT-STO** (MON-08), new: `the_whole_days_total_is_restored_from_a_full_log` writes 1000 drinks of 1 ml to a 32 KB
  log, one a minute, and restarts twice. Today the total is 660 ml. The second restart follows a record with a total of
  0.
- **CT-MON** (MON-05, MON-08), new: `a_drink_logged_as_midnight_passes_stays_in_the_old_day` lets midnight pass while
  the log is busy, and restarts. Today yesterday's drink is in the new total.
- **SIM-DAY** (MON-08), new: `the_total_of_a_long_day_survives_a_restart` is the example above. It compares the total,
  rates, target and log with the test's own values, and the screen with a new reference image.

**UT-CALC** (MON-08) gets a test of the new rule on its own.

The helper in `full_log.rs` writes totals that leave out the record's own drink, which the coaster never does. It is
corrected. All other `smartcoaster-core` and simulated coaster tests pass with the trial version. The soak test has not
been run with it yet.

**Log.** These will be written first, and seen to fail. There was no trial version of part 2:

- **CT-STO** (NVM-04): a full log keeps at least the newest 28 days, in order.
- **CT-STO** (MON-07, NVM-05): finding the last hour in a full log takes fewer flash reads than a set limit, and other
  tasks run in between.
- **CT-STO** (NVM-02): the records of a 32 KB log are all in the new log, in order, after an update. Tried with a log
  that is empty, part full and full, and with the power lost at every step. Settings are unchanged.
- **CT-STO** (NVM-02): records written by older firmware after going back to it are added.
- **CT-STO** (NVM-05): clearing a full log erases one sector at a time.

Two existing tests expect the old size, so approving this record also approves these changes to them:

- `full_log_keeps_the_newest_10_hours` expects 596 to 680 records. It becomes `a_full_log_keeps_the_newest_28_days`, in
  `log_size.rs`, and expects 43,436 to 43,520.
- `log_commands_read_fill_and_clear_the_history`, for the simulated coaster, writes 1000 records and expects at most
  680. It will write enough to fill the new log.

With the larger log, the long day in SIM-DAY would pass without part 1 too. CT-STO keeps checking part 1 by itself, with
a 32 KB log.

**On a coaster,** through bench jobs, if the bench allows it: the time to read a full log, the time to move the old
records, and that settings are kept. The report will say what was run.

## Changes to grounding documents

**Requirements**, sections 2 and 8:

```diff
-| MON-08 | Today's total and the last-hour figure shall be restored after a power cycle. | Partial | The log holds roughly 10-11 hours (see NVM-04), so drinks earlier in the day than that are lost from the total. |
+| MON-08 | Today's total and the last-hour figure shall be restored after a power cycle. | Implemented | `drink_monitoring.rs`. Each log record holds the day's total, so drinks that are no longer in the log still count. |
-| NVM-04 | When the log is full, the oldest entries shall be overwritten. | Implemented | `historical/log_config.rs`. Capacity is 32 KB, estimated at 10-11 hours at one entry a minute. |
+| NVM-04 | The log shall hold at least the last 28 days. When it is full, the oldest entries shall be overwritten. | Implemented | `historical/log_config.rs`. Capacity is 2 MB, which is 28 days at one entry a minute and 100 more a day. |
```

**Architecture**, section 6.1:

```diff
-| `0x10412000` | `0x10FF6000` | About 11.9 MB | Unused |
-| `0x10FF6000` | `0x10FFE000` | 32 KB | Consumption log |
+| `0x10412000` | `0x10DF6000` | About 9.9 MB | Unused |
+| `0x10DF6000` | `0x10FF6000` | 2 MB | Consumption log |
+| `0x10FF6000` | `0x10FFE000` | 32 KB | Former consumption log. Its records are moved at the first start after an update |
```

**Architecture**, section 6.3, and the picture in section 7.5, where "Find the first entry, 5 at a time" becomes "Skip
the entries before the start time":

```diff
-Each field after the timestamp starts with a one-byte type tag. Reading back uses only the timestamp and the last
-field. A full log holds 596 to 680 entries, which is 9.9 to 11.3 hours at one entry a minute.
+Each field after the timestamp starts with a one-byte type tag. Reading back uses only the timestamp, the total and the
+last field. A full log holds 43,436 to 43,520 entries, which is about 30 days at one entry a minute.
+
+The timestamp is the time that the total was worked out, not the time of writing. After a restart, the day's total is
+restored from today's entries, oldest first. After each one it is the larger of the total so far plus the entry's
+consumption, and the entry's own total. Drinks that have been erased from the log are therefore still counted. The first
+entry after a restart has a total of 0, because it is written before the total is restored.
+
+Reading goes through the log once, from the oldest entry, and lets other tasks run after each 4 KB. Clearing erases one
+sector at a time and leaves out empty ones, because interrupts are off during an erase.
+
+Firmware up to v2026.1.0 had a 32 KB log at `0x10FF6000`. At start-up, before any request for the log, the storage task
+copies the entries it finds there to the end of the log, then erases them. If the power fails, the next start carries on.
```

**Verification plan**, section 3.3, in the row for CT-STO, and section 3.5, in the row for SIM-DAY:

```diff
-log wraps and drops the oldest;
+log wraps and drops the oldest, and the whole day's total is still restored; entries moved from the former log;
```

```diff
-checking totals, rates, targets, log and screens each hour, then midnight |
+checking totals, rates, targets, log and screens each hour, then midnight; a restart in the evening |
```

**Verification plan**, section 6, known start:

```diff
-- **Known start:** each run erases the settings and history area (40 KB at `0x10FF6000`), then flashes the bootloader and
+- **Known start:** each run erases the settings and history area (2 MB + 40 KB at `0x10DF6000`), then flashes the bootloader and
```

**Verification plan**, section 9:

```diff
-| MON-08 | CT-MON, CT-STO | HT-05 |
+| MON-08 | UT-CALC, CT-MON, CT-STO, SIM-DAY | HT-05 |
-| MON-07 | UT-CALC, CT-MON | HT-05 |
+| MON-07 | UT-CALC, CT-MON, CT-STO | HT-05 |
-| NVM-02 | UT-LOG, UT-SET | RT-04 |
+| NVM-02 | UT-LOG, UT-SET, CT-STO | RT-04 |
```

**Open items:** none. Amendment 2 adds two.

**UI specification:** none.

## Amendment 1: a log that covers a month

| | |
|---|---|
| **Status** | Rejected |
| **Date proposed** | 2026-12-31 |
| **Rejected by** | Paul Hampson, 2026-12-31. Consider changes for daylight saving time. Replaced by [Amendment 2](#amendment-2-daylight-saving-time-and-a-wrong-date) |

Clearing a full log takes four times as long as with 512 KB, and records stay in the log for a month. Two additions deal
with that:

- **The drink monitor does not wait while the log is cleared.** Until now, the storage task locks the queues of requests
  for as long as it uses the flash. The drink monitor would stand still for an estimated 25 seconds. With this change,
  the queues are locked only to take a request. A request to read the log during clearing is answered at once, as if the
  log were empty.
- **Only records from the time asked for count.** Until now, the coaster looks for the first record of the last hour, or
  of the day, and counts all that come after it, whatever their time. If the clock has been set to a later date by
  mistake, the records from then count until they are overwritten. That took 11 hours, and would now take a month. With
  this change, the time of each record is checked, and records with a time that is still to come are left out.

**Without them,** the coaster would not notice drinks for a while after "Clear logged data", and a mistake with the clock
could make the total wrong for a month.

**Drawback:** after the clock is set back, drinks with a later time are left out after a restart, until that time has
come.

**User interface:** no screen has a new design.

**Verification:** CT-STO checks that the log can be used while it is cleared, and that only records from the time asked
for are read. CT-MON checks that drinks logged while the clock was ahead do not count after a restart. All three were
seen to fail first.

## Amendment 2: daylight saving time, and a wrong date

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31. Consider small corrections of the clock too, see below |
| **Requirements** | MON-07 and MON-08. TIM-03 and TIM-04 stay Planned |

### What a clock change does

The coaster has no time zone. The clock and the log hold local time, and the user changes the clock by hand for daylight
saving time. These cases were tried on a computer, with a drink of 150 ml, a change of an hour, then a restart:

| Change | Approved record | Amendment 1, rejected |
|---|---|---|
| Back an hour, as in autumn | Total 150 ml, last hour 150 ml. Right | **Total 0 ml, last hour 0 ml. Wrong** |
| Forward an hour, as in spring | Total 150 ml, right. Last hour 0 ml | The same |

After a change back, the drinks of the last hour have a time that is still to come. Amendment 1 took them for mistakes and
left them out.

What stays wrong is the same as in the released firmware, and lasts for up to an hour:

- After a change back, the last hour can include the drinks of two hours.
- After a change forward, the last hour leaves out drinks from before the change.
- If a change moves the clock across midnight, the total starts again.

These need a log in UTC, see below.

### Decision

1. **Leave out only records that are more than a day ahead of the clock.** A change for daylight saving time, or for any
   other time zone, is never more than a day. A wrong date, month or year is, and its records would otherwise count for up
   to a month.
2. **Check the time of each record,** and not only that of the first one that is found.
3. **Do not let the drink monitor wait while the log is cleared,** as in Amendment 1. The reason for the rejection does
   not concern this part.

| Case | Without this amendment | With it |
|---|---|---|
| Clock an hour back or forward | As in the table above | The same |
| Date set months ahead by mistake, 150 ml drunk, date corrected, 30 ml drunk, restart | Total 180 ml, for up to a month | Total 30 ml |
| "Clear logged data" with a full log | No drinks are noticed for an estimated 25 seconds | Drinks are noticed |

No screen has a new design.

### Small corrections of the clock

Later, a connected computer may send the time and correct the clock by a few seconds. This was tried on a computer, with
the rule above:

| Correction | Result |
|---|---|
| 1, 5 or 30 seconds, back or forward | Total and last hour right, also after a restart. A record that is a few seconds ahead still counts |
| Forward across midnight | The new day starts at once. Right |
| Back across midnight | The new day starts twice. A drink of 20 ml in the seconds between midnight and the correction disappears from the total, and comes back with a restart |

- The last hour begins and ends a few seconds earlier or later. That does not matter.
- The record each minute is not affected, because a timer of its own sets the pace, not the clock.

Only the last case is wrong. It needs a drink in the few seconds after midnight and a correction just then, so this change
leaves it. It is best avoided where the time is sent, for example by not correcting the clock close to midnight.
OI-0022 records this for when that feature is designed.

### Later: time zones, and the log in UTC

With the log in UTC, a change of an hour does not move any record, and all three points above are solved. It is not part of
this change, because it needs more than the log:

- The coaster has to know its time zone, or at least its offset from UTC. That is TIM-03 and TIM-04, which are planned.
- The day still begins at local midnight, so the offset is needed for every total.
- The clock chip would run in UTC, and the date and time screen would convert.
- Records from before hold local time, and nothing in them says so. They need a mark or a conversion.

An open item records this. The larger log makes it more useful to settle this before history is shown or transferred
(NVM-10), because a month of records can include a change.

### Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Leave the approved record as it is | No more change | A wrong date can make the total wrong for up to a month, and drinks are missed during a clear |
| Leave out records more than an hour ahead | Catches smaller mistakes | Wrong after a journey to another time zone |
| Log in UTC now | Solves the last hour too | A larger change with new screens and a new format, see above |

**Drawback:** a clock that was less than a day ahead by mistake is not noticed. Its records count until their day has
passed, which is at most two days.

### Verification

- **CT-MON** (MON-07, MON-08): `drinks_count_after_a_change_for_daylight_saving_time_and_a_restart` tries both changes. It
  passes with the approved code, and fails with the rule of Amendment 1. It is already included.
- **CT-MON** (MON-07, MON-08): drinks logged with a date months ahead do not count after a restart.
- **UT-CALC** (MON-07, MON-08): the limit of a day, also at the end of a month, of a year and in a leap year.
- **CT-STO** (NVM-05, SET-10): the log can be used while it is being cleared.

- **CT-MON** (MON-07, MON-08): drinks still count after a correction of 1, 5 and 30 seconds in either direction.

### Changes to grounding documents

**Architecture**, section 6.3. In the picture in section 7.5, "Take the request and keep the lock" becomes "Take the
request":

```diff
-Reading goes through the log once, from the oldest entry, and lets other tasks run after each 4 KB. Clearing erases one
-sector at a time and leaves out empty ones, because interrupts are off during an erase.
+Reading goes through the log once, from the oldest entry, and lets other tasks run after each 4 KB. The time of every
+entry is checked, because the clock can have been changed. The drink monitor leaves out entries that are more than a day
+ahead of the clock, which come from a wrong date. Smaller differences come from daylight saving time or another time
+zone. Clearing erases one sector at a time and leaves out empty ones, because interrupts are off during an erase. A
+request to read the log during clearing is answered as if it were empty.
```

**Open items:** OI-0021, the log in UTC, and OI-0022, a correction across midnight.

## Amendment 3: find the last hour quickly

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | MON-07, MON-08 and NVM-05 |

### Measured on a coaster

The approved version was run on the test coaster with a full 2 MB log, and with a full 32 KB log to move. The build also
had the additions of Amendment 1, which do not change how much is read.

| What | Time |
|---|---|
| Finding the last hour in a full log | **6.0 s**, each of 4 times |
| Restoring the day's total after a start, full log | 6.2 s, and then 6.0 s for the last hour |
| Moving 660 old records, once after the update | 9.1 s |
| Settings and calibration | Unchanged, byte for byte |

The drink monitor reads the last hour at start-up and then every minute, and waits for it. So it would not watch the scale
for a tenth of the time, and would notice some drinks late. After a start, it would take 12 seconds until it watches the
scale. That is too slow to release. The assessment above compared the number of reads with that of today, but a read takes
about 70 µs, which was not known.

By the same rate, the released firmware needs about 5 seconds when its 32 KB log is full. That has not been measured.

### Decision

**Start reading near the end of the log.** Look at the first record of each 4 KB sector, from the newest sector back. Stop
at the first one that is from before the time asked for, and read from there to the end. The time of each record is still
checked, as in Amendment 2.

```mermaid
flowchart LR
    subgraph log["At 14:10, the last hour is wanted: from 13:10"]
        d["Newest sector<br/>starts 14:02"] -- "too late, look back" --> c["Sector before it<br/>starts 12:40"]
        c -- "early enough" --> r["Read from 12:40 to the end,<br/>and use the records from 13:10 on"]
    end
```

| Reads in a full log | Approved | With this amendment |
|---|---|---|
| Last hour | 88,466, measured as 6.0 s | 253 to 2,225, about 0.02 to 0.15 s |
| Whole day | The same, measured as 6.2 s | 3,133 to 5,105, about 0.2 to 0.35 s |

The times with this amendment are calculated from the number of reads. They are to be measured on the coaster before
release.

### Changes of the clock

- **An hour, or a few seconds:** the results are the same as in Amendment 2. The same tests pass.
- **A date set back by mistake,** for example to last year, and then corrected: a restart on that day leaves out most
  drinks from before the mistake. The total on the screen has started again by then too.

No screen has a new design.

### Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Leave the approved version as it is | No more change | 6 seconds each minute without watching the scale |
| A smaller log, such as 512 KB | No new code | Still about 1.5 seconds each minute, and only 7 days |
| Keep the last hour in RAM | No reading each minute | A larger change to MON-07, and the start-up would still take 6 seconds |

**Drawbacks:** the storage library cannot start in the middle. The new code gives it a view of the last sectors only, and
finds the newest sector from the two marks that the library writes in each one. An update of the library has to keep them.
A test compares this reader with the library's own.

### Verification

- **CT-STO** (MON-07, NVM-05): the last hour, and a whole day, are found in a full log within a set number of reads.
- **CT-STO** (NVM-02, NVM-04): the new reader and the library's own give the same records, also after the power was lost at
  every step of a write or a clear. Reading from each entry of a log that has wrapped gives the right ones.
- **On a coaster:** the time to find the last hour in a full log, and to restore the total.

A trial version passes these, all other `smartcoaster-core` tests and the simulated coaster with its soak test.

### Changes to grounding documents

**Architecture**, section 6.3. In the picture in section 7.5, "Skip the entries before the start time" becomes "Find the
sector with the start time, from the newest back":

```diff
-Reading goes through the log once, from the oldest entry, and lets other tasks run after each 4 KB. The time of every
-entry is checked, because the clock can have been changed. The drink monitor leaves out entries that are more than a day
+Reading a full log takes about 6 seconds. To read from a start time, the storage task looks at the first entry of each
+4 KB sector, from the newest sector back, until one is before that time. It reads from there to the end, and lets other
+tasks run after each 4 KB. The time of every
+entry is checked, because the clock can have been changed. The drink monitor leaves out entries that are more than a day
```

**Open items:** none.

## Amendment 4: read settings without waiting for the storage

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | NVM-02 and NVM-05 |

### The problem

On the test coaster, the version with Amendment 3 stopped at start-up, both times that it was tried. The 2 MB log was full,
and the former log had about 620 records to move. After 45 seconds, no record had been moved. On a computer, the same data
is moved without a problem.

This is the explanation:

- To move records, the storage task first reads the whole new log. If that is full, it uses the storage for
  several seconds.
- About 200 ms after the start, the LED and weighing tasks ask for settings. Each one first waits for the storage.
- The queue for the storage has room for one task. When two wait, each one takes the other's place and wakes it, without
  end.
- Both run in an interrupt on the same core as the storage task, so the storage task never carries on.

A test on a computer shows that the two tasks keep waking each other. That the coaster stops for this reason has not been
seen directly, but it no longer stops with the change below.

```mermaid
sequenceDiagram
    participant LED as LED task (interrupt)
    participant W as Weighing task (interrupt)
    participant ST as Storage task (same core)
    ST->>ST: Use the storage to read the log
    LED->>LED: Wait for the storage
    W->>LED: Wait for the storage, which wakes the LED task
    LED->>W: Wait again, which wakes the weighing task
    Note over LED,W: Goes on for ever
    Note over ST: Never runs again, so the storage is never free
```

**Who can meet it:** a coaster that goes back to older firmware for a while, and is then updated again when the 2 MB log
is well filled. The first update finds an empty log and uses the storage for a much shorter time, but the same can
happen in that time. The first update was tried once on the coaster, see Amendment 3, and it worked.

### Decision

**A task that reads a setting waits only until the settings have been loaded, and not for the storage.** Settings are
kept in RAM, so the storage is not needed. The check does not use the queue. It looks every 200 ms until the settings
are loaded, as the architecture says already, and again after 5 ms if another task is using them at that moment.

`FlashSettingsAccessor` then needs no reference to the storage. [DR-0008](DR-0008-hardware-traits.md) considered this
and did not adopt it, because a setting could then be read while the storage task reads the log, which changes timing.
That is now what is needed. The rest of DR-0008 stays.

**Effect for the user:** the screen, the LEDs and the scale start while old records are being moved. No screen has a new
design. The reference images of the simulated coaster do not change.

### Measured on a coaster

An earlier form of this change was tried once, with the same full log and old records:

| What | Amendment 3 only | With the change |
|---|---|---|
| Moving 621 old records | Never ends | Done 10.2 s after the start. All are there, in the right order |
| Restoring the day's total from 1,441 records | Not reached | 1.0 s, and the right total, 270 ml |
| Finding the last hour in a full log, about 90 records | Not reached | 0.34 s after the start, 0.04 s a minute later. It was 6.0 s before Amendment 3 |
| Settings and calibration | Unchanged | Unchanged, byte for byte |

In that form, the LED and weighing tasks still waited until the storage was free, about 3 seconds after the start. In the
proposed form they do not.

**Added after the approval:** the proposed form was started 8 times on the coaster with a full log and old records to move,
and never stopped. In 2 of the starts it copied records. In the other 6, the new log already had them.

| What | Proposed form |
|---|---|
| Scale has its calibration | 0.2 s after the start, while the records are being moved |
| Moving 615 and 654 old records | Done 14.0 s and 14.6 s after the start. Every record is in the new log, in the right order |
| Restoring the day's total from about 1,550 records | 0.8 to 0.9 s once the move is done, and the right total, 300 ml |
| Finding the last hour in a full log, about 170 records | 0.21 to 0.28 s |
| Settings and calibration | Unchanged, byte for byte |

The move takes longer than with the earlier form. The likely reason is that the other tasks now run at the same time. After
such an update, the day's total is shown about 15 seconds after the start, once.

### Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Leave it as it is | No more change | The coaster can stop at start-up, each time it is switched on |
| Free the storage often while the log is read | The wait is shorter | Two tasks can still wait at the same moment, and then the coaster stops. The log could change during the read |
| Move the records after the settings have been read by all tasks | Small change | Depends on the order in which tasks start |
| A lock with a queue for several tasks | Solves it for every use | A new kind of lock, only for something that does not need the storage |

**Drawback:** a setting can now be read while the log is read. The value is the same, because it comes from RAM.

### Verification

- **CT-STO** (NVM-02, NVM-05), new: `tasks_of_a_higher_priority_do_not_keep_the_storage_task_from_running` has two tasks
  read a setting while the storage is in use. It fails with the present code, because they keep waking each other.
- **On a coaster:** the start with a full log and old records to move, before and after this change.

### Changes to grounding documents

**Architecture**, the class diagram in section 3.3:

```diff
-    FlashSettingsAccessor --> StorageManager
```

**Open items:** none.

## Amendment 5: keep settings and input working while the storage is busy

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | NVM-01, NVM-05, DSP-02 and SET-10, whose statuses do not change |

### The problem

This record says that a setting changed during a clear "is used at once", and that input carries on while old records are
moved. A review of the code found three cases in which that is not true. They were found by reading the code. The tests
below are to reproduce them.

| While | What the user does | What happens |
|---|---|---|
| A full log is cleared, about 25 s, or old records are moved, about 14 s | Changes settings more than 4 times. Each step to another monitoring layout counts as one | The queue for settings has 4 places. Later changes are neither used nor saved, and the user is not told. A new calibration can be lost in the same way |
| The same | Changes the daily target, then switches the target type to Hourly and back to Daily | The old target is used again, until the next change or a restart. The menu shows old values too |
| Old records are moved | Turns the encoder or presses the button, about 20 times in all | The drink monitor waits for the log and does not read its messages. The channel fills up, and the screen ignores all input until the move ends |

The queue and the old values are not new, but with a 32 KB log the storage was busy for a much shorter time.

### Decision

1. **Keep one waiting value for each setting, in place of the queue of 4.** A new value for a setting replaces the one that
   is waiting. There is room for every setting, so a change is never refused. Values are saved in the order in which they
   were last changed.
2. **Reading a setting gives the waiting value, if there is one.** If it then cannot be written to flash, it is dropped and
   the saved value counts again, as now.
3. **The drink monitor reads its messages while it waits for the log at the start.** If the user clears the log in that
   time, it does so as soon as the wait is over, before it shows a total. If a setting changes in that time, it reads its
   settings again then.

```mermaid
flowchart LR
    u["Setting is changed"] --> w["Waiting value,<br/>one for each setting"]
    w -- "storage is free" --> f[("Flash")]
    f --> c["Saved value in RAM"]
    r["Setting is read"] -- "first" --> w
    r -- "if none is waiting" --> c
```

A setting is still saved only after the clear or the move, as this record says. If the power fails before that, the change
is lost.

**Order of the move:** it stays as approved. Old records are moved before any request for the log.

**Stored data:** no format changes.

### User interface

No screen has a new design, and no wording changes. Input and new settings work in the cases above, as they do at any
other time. After an update, the day's total is still shown about 15 seconds after the start.

### Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Save waiting settings after each sector that is cleared, and after each few records that are moved | A change is in flash sooner | The queue can still fill up while the whole new log is read before a move, which can take 6 seconds. The code for the log would also have to know about settings |
| A longer queue | Smallest change | Turning the encoder fills a queue of any length |
| Make the channel to the drink monitor longer | Smallest change | It fills up too, only later |
| Restore the total before old records are moved | The drink monitor hardly waits | The total would be wrong on the day of the update, because its records are still in the former log |

**Drawbacks:**

- 12 waiting values need more static RAM than the queue, estimated at 100 to 200 bytes. Measured after the
  approval: 152 bytes.
- The monitoring screen tries again if its layout cannot be saved ([DR-0022](DR-0022-retry-saving-the-monitoring-layout.md)).
  It no longer needs to, because no change is refused. That code stays, because the interface for settings can still give
  an error.

### Verification

These are to be written first, and seen to fail:

- **CT-STO** (NVM-01, NVM-05, SET-10): more than 4 changes while a full log is cleared, with all three calibration values
  among them. Each is read back at once, and all are there after a restart.
- **CT-STO** (NVM-01, NVM-05): the same while old records are moved.
- **CT-MON** (SET-10): a daily target that is changed during a clear still counts after a switch to Hourly and back.
- **CT-APP** (DSP-02, NVM-05): many turns and presses while old records are moved. Each reaches the screen, and the settings
  open. A clear and a new target in that time also count once the move is done.

**One existing test has to change.** `settings_survive_a_restart` in `settings_storage.rs` expects that a fifth change is
refused with `SaveQueueFull`. It is to expect that the change is accepted, and that the last value is saved. The rest of
the test stays, also the part in which the flash cannot be written. Approving this amendment also approves this change.

**On a coaster:** nothing new is planned. A bench job cannot turn the encoder or press the button.

### Changes to grounding documents

**Architecture**, the picture in section 5.3:

```diff
-        ss["SETTINGS_STORE<br/>cache + save queue (4)"]
+        ss["SETTINGS_STORE<br/>cache + one waiting value for each setting"]
```

**Architecture**, section 7.5, after the text on the read each minute:

```diff
 The storage task cannot save settings or write to the log while it is sending entries.
+
+At the start, the drink monitor waits for the log until the entries of older firmware have been moved, which can take 15
+seconds. It keeps reading its messages in that time, because a full `APP_CHANNEL` stops the button and encoder. A request
+to clear the log, and changed settings, are dealt with when the wait is over.
```

**Architecture**, section 7.6. In the picture, "Add to save queue" becomes "Keep as the waiting value", and "Process save
queue" becomes "Save waiting values":

```diff
-- `save_setting` returns before the value is in flash or in the cache. Use the value in the message; reading it
-  back straight away can return the old one.
-- The queue has four free slots. When it is full, `save_setting` returns `SaveQueueFull` and sends no message.
-  Callers must not panic. Most log it and drop the change. The monitoring screen tries again until its layout is saved.
+- `save_setting` returns before the value is in flash. Reading it back gives the new value straight away.
+- There is one waiting value for each setting, and a newer one replaces it. A change is therefore never refused, however
+  long the storage is busy. If a value cannot be written to flash, it is dropped and the saved one counts again.
```

**Verification plan**, section 3.3, in the rows for CT-MON, CT-APP and CT-STO:

```diff
-target changes while running;
+target changes while running, also while the log is cleared;
```

```diff
-quick layout changes while the storage task is busy |
+quick layout changes while the storage task is busy; input while old log entries are moved |
```

```diff
-entries moved from the former log;
+entries moved from the former log; many settings changed while the log is cleared or entries are moved;
```

**Open items:** none.

## Amendment 6: finish a clear after a loss of power

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-31 |
| **Approved by** | -. The developer chose on 2026-12-31 to store a mark. The details below are proposed |
| **Requirements** | SET-10 and NVM-02, whose statuses do not change |

### The problem

Clearing a full log takes an estimated 25 seconds. The figures go to 0 at once, so the user sees a clear that looks
finished. If the power is lost in that time, only a part of the log has been erased. At the next start, the day's total
and the rest of the history come back.

### Decision

**Store a mark before the first sector is erased, and remove it after the last one.** If the mark is there at a start, the
storage task finishes the clear before anything else uses the log.

```mermaid
flowchart TD
    a["User confirms the clear"] --> b["Store the mark"] --> c["Erase the log,<br/>one sector at a time"] --> d["Remove the mark"]
    s(["Start"]) --> m{"Is the mark there?"}
    m -- "yes" --> c2["Erase the log,<br/>one sector at a time"] --> d2["Remove the mark"] --> f
    m -- no --> f["Move old records,<br/>if there are any"] --> n["Start as usual"]
```

- **Place:** key 12 in the settings area, as a number: 1 while a clear is under way, and 0 after it. It is not a setting.
  It is not in the settings menu, and the settings code does not load it.
- **During the clear at a start,** a request to read the log is answered as if it were empty, as in any clear. So the
  total of 0 is shown at once, and drinks are noticed. The one exception is when there are also records of older firmware
  to move. The request then waits, because those records count.
- **If the mark cannot be stored,** the log is cleared all the same, as now.
- **If an erase fails while the power is on,** the mark is removed. Otherwise the next start would also erase what has been
  logged since.

**Stored data:** one new key. No existing key or format changes. A coaster without the key has no clear to finish. Older
firmware does not look at it, and keeps it. If a coaster goes back to older firmware in the middle of a clear, the clear is
finished after the next update. The records that the older firmware wrote are in the former log, so they are kept and moved.

**Flash wear:** two more small writes to the settings area for each clear.

### User interface

No screen has a new design. After a loss of power during a clear, the total and the last hour are 0, and not the old
figures.

### Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Leave it as it is | No change to stored data | A history that the user has cleared comes back |
| Erase the newest sectors first | No mark needed. Today's total does not come back | The older history does |
| Put the mark in the log area | The settings area is not used | It needs a sector of its own, or a change to how the log is stored |
| Store the time of the clear, and leave out older records | The clear would count at once | The clock can be changed, so records could be left out by mistake |

**Drawbacks:**

- The mark is stored when the storage task begins the clear, usually within a second. If the power is lost before that,
  nothing has been cleared. With Amendment 5, this can take up to 15 seconds if the user confirms a clear while old records
  are being moved, which happens once after an update.
- If the power is lost after the last erase and before the mark is removed, the next start looks through the empty log
  again. That is estimated to take a few seconds.

### Verification

These are to be written first, and seen to fail:

- **CT-STO** (SET-10): the power is lost at every step of a clear, and the storage starts again. The log is then either as
  before, if the clear had not begun, or empty. Records written after that are kept, also after one more start.
- **CT-STO** (SET-10): a request to read the log is answered while a clear is being finished at a start.
- **CT-STO** (SET-10, NVM-02): with a clear to finish and old records to move, only the old records are in the log, and
  the request to read it waits for them.
- **CT-STO** (SET-10): an erase that fails with the power on leaves no mark.
- **On a coaster,** through a bench job: a start with a full log and the mark in flash. The log is then empty, the mark is
  gone, and the calibration is unchanged. The job copies the settings and calibration first, and puts them back.

### Changes to grounding documents

**Architecture**, section 6.2, after the table of settings:

```diff
+Key 12 is in the same place, but is not a setting. It is 1 while the consumption log is being cleared, and 0 or missing
+otherwise (section 6.3). Do not use this number for a setting.
```

**Architecture**, section 6.3, after the text on clearing:

```diff
 request to read the log during clearing is answered as if it were empty.
+
+Clearing a full log takes about 25 seconds. A mark, key 12 in the settings area, is stored before the first sector is
+erased and removed after the last. If the power is lost in between, the storage task finishes the clear at the next start,
+before old entries are moved. Reads are answered as empty in that time too, unless there are old entries to move.
```

**Architecture**, section 7.7. In the second picture, "Erase the log area" becomes "Store the mark, erase the log area,
remove the mark".

**Verification plan**, section 3.3, in the row for CT-STO:

```diff
-power lost at every flash operation in turn, after which data must still be readable |
+power lost at every flash operation in turn, after which data must still be readable; power lost during a clear, which the next start finishes |
```

**Open items:** none.

## Amendment 7: count new drinks while the log is cleared

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-31 |
| **Approved by** | -. The developer chose on 2026-12-31 to include the new records. The details below are proposed |
| **Requirements** | MON-07 and SET-10, whose statuses do not change |

### The problem

While the log is cleared, a request to read it is answered as if it were empty (Amendment 2). A drink in that time is
added to the last-hour figure at once. Its record waits in RAM until the clear is over. If the read of each minute comes
before that, it does not find the drink, and the last-hour figure goes to 0 until the next read, a minute later. The LED
colour can be wrong for that time too. The day's total is right.

### Decision

**A read during a clear gives the records that are waiting to be written,** from the time asked for on, and then ends. If
the user has cleared the log again in the meantime, only the records after the last clear are given.

| At a read during a clear | Now | With this amendment |
|---|---|---|
| Nothing drunk since the clear | 0 ml | 0 ml |
| 150 ml drunk since the clear | 0 ml for up to a minute | 150 ml |

This also holds while a clear is finished at a start (Amendment 6). The records are written to the log after the clear, as
now. Outside a clear nothing changes, because waiting records are written before a read.

**Stored data:** no change.

### User interface

No screen has a new design. The last-hour figure and the LEDs stay right during a clear.

### Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Leave it as it is | No more change | A drink disappears from the last hour for up to a minute |
| Answer the read only after the clear | No new code for reading | The drink monitor would wait for up to 25 seconds, and not watch the scale |
| Leave out the update of each minute during a clear | Small change | The drink monitor would have to know what the storage task is doing |

**Drawback:** there is room for 7 waiting records. If there are more during one clear, the later ones are lost, as now, and
their drinks are missing from the last hour. A drink, a changed target and each return to the monitoring screen need one
each. The day's total is not affected, because every record holds it.

### Verification

These are to be written first, and seen to fail:

- **CT-STO** (MON-07, SET-10): records that are logged during a clear are read during it, from the time asked for, and are
  in the log once each afterwards. The records from before the clear are not read. The same with a second clear waiting.
- **CT-MON** (MON-07, SET-10): the last-hour figure still has a drink from during a clear after the update of each minute.

### Changes to grounding documents

**Architecture**, section 6.3:

```diff
-request to read the log during clearing is answered as if it were empty.
+request to read the log during clearing gets only the entries that have been logged since and wait to be written.
```

In the text that Amendment 6 adds there, "Reads are answered as empty in that time too" becomes "Reads are answered in the
same way in that time".

**Verification plan**, section 3.3, in the row for CT-STO:

```diff
-60-second read with a full log;
+60-second read with a full log; new entries read while the log is cleared;
```

**Open items:** none.
