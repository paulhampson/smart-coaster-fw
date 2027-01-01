# DR-0062: Keep an error log that the user can read on the coaster

| | |
|---|---|
| **Status** | Approved, with a proposed [amendment](#amendment-store-the-start-of-a-repeat-at-once) |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31: all of the proposed options (A) |
| **Requirements** | NVM-08. Also touches NVM-02 and SET-03 |
| **Related** | Issue [#100](https://github.com/paulhampson/smart-coaster-fw/issues/100). Builds on [DR-0037](DR-0037-keep-reading-messages-after-a-scale-error.md), [DR-0051](DR-0051-report-a-scale-that-stops-answering.md) and [DR-0046](DR-0046-restore-the-whole-days-total.md) |

## Context

An error is shown only while it lasts, or goes only to the debug log, which needs a debug probe. If the scale fails for
a minute and then works again, nothing is left to look up.

Issue #100 lists six points to decide. What limits the choice:

- **USB:** the released application does not use USB. Only the bootloader does, and coasters in use keep their old one.
- **Flash:** about 9.9 MB are unused. The settings and the consumption log must stay where they are.
- **Clock:** the clock can be wrong, not set, or itself be what has failed.
- **Display:** six rows of 21 characters.

## Decision

The developer chose the proposed option for each of the six points: **1A, 2A, 3A, 4A, 5A and 6A**. The rest of this
record describes the design with these options.

| Point | Chosen | Other options |
|---|---|---|
| 1. Which errors, and their ends | **1A.** Scale, calibration, clock, display and storage errors, with the time that each ended | **1B.** The same, without the end. **1C.** Scale errors only |
| 2. How to read it | **2A.** On the coaster's screen, one error at a time | **2B.** On the screen, as a list with one short row for each error. **2C.** By USB, on the web page or with the command-line tool |
| 3. What an entry holds | **3A.** Kind of error, first and last date and time, how often | **3B.** Kind of error and one time |
| 4. How many, and where | **4A.** The newest 100, in 16 KB of unused flash just below the consumption log | **4B.** More: about 1000, in 128 KB, read from flash when needed. **4C.** In the settings area |
| 5. Errors that repeat | **5A.** The same error again within an hour adds to its entry | **5B.** One entry for each kind of error and day. **5C.** No limit: an entry each time |
| 6. Clearing it | **6A.** Its own menu item, with a Yes/No screen | **6B.** Cleared together with the logged data. **6C.** It cannot be cleared |

### Which errors (1A)

| Shown as | Logged when | Ends when |
|---|---|---|
| `Scale not answering` | A regular reading fails | A regular reading works |
| `Calibration failed` | The scale fails during calibration, or the mass is not detected | At once |
| `Clock not answering` | The clock cannot be read | It can be read |
| `Clock was not set` | A new date and time cannot be stored in the clock | At once |
| `Display not answering` | A picture cannot be sent to the display | One can be sent |
| `Setting not saved` | A setting cannot be written to flash | At once |
| `Drink log not written` | An entry of the consumption log is lost | At once |
| `Drink log not read` | The consumption log cannot be read | At once |

Not logged: a panic, because the coaster stops and must not write to flash in that state; and damaged entries of the
consumption log, which are left out each time that it is read.

### Entries (3A, 5A)

- An error of the same kind that comes back within one hour of the last one belongs to the same entry. The entry keeps
  the first and last time, and counts how often the error happened. After an hour without it, or a restart, a new entry
  begins.
- The hour is measured by the processor's own timer, so a change of the clock does not matter.
- **Time not known yet:** an error just after the start is stored as soon as the clock has been read, with the right
  time. If the clock does not answer within 5 s of the start, the time is stored as not known. If the clock fails later,
  the time is worked out from the last one read.
- **Power lost during an error:** its end is shown as not known.

### Storage (4A)

```mermaid
flowchart LR
    tasks["Weighing, clock, display,<br/>application and storage tasks"] -- "error started or ended,<br/>without waiting" --> ram["ERROR_LOG in RAM<br/>newest 100 entries"]
    ram -- "changed entries" --> sto["storage_task"]
    sto --> fl[("Error log area<br/>16 KB of flash")]
    fl -- "at the start" --> ram
    ram --> screen["Error log screen"]
```

- The entries are kept in RAM, about 2 KB, so the screen does not wait for flash and still works if the flash has
  failed.
- In flash they are key/value pairs in an area of their own, with `sequential_storage::map`, as the settings are. There
  are 100 places. A new entry takes the place of the oldest one. Changing an entry never pushes out another.
- **Wear:** the start of an error and its first end are stored at once. After that, an entry is stored at most every 10
  minutes. If all eight errors repeated without a pause, each sector would be erased about twice a day. Flash of this
  kind is usually rated for 100,000 erases, which is more than 100 years.
- **Clearing** stores the number of the newest entry that has been cleared, in one write. If the power is lost, the log
  is either cleared or not.
- If the area cannot be read at the start, it is erased and the log begins again. If an entry cannot be stored, it stays
  in RAM and is tried again later. That failure is not logged itself.

### Existing coasters

The area is `0x10DF2000` to `0x10DF6000`. No firmware has used it. The storage partition begins 16 KB earlier, so every
offset in it grows by 16 KB, and the addresses of the settings and of both consumption logs stay the same. Nothing is
moved or converted. If older firmware is installed again, it ignores the error log.

## User interface

The menu, the confirmation and the screens below are drawn with the firmware's fonts at three times their size. The menu
and the confirmation come from the real screen code. The error log screens are **wireframes**.

**Menu.** `Device & System` gets two items after `Heap Status`:

| Now | After | After, on `Clear Error Log` |
|---|---|---|
| ![Menu now](../images/decisions/DR-0062-menu-now.png) | ![Menu after](../images/decisions/DR-0062-menu-after.png) | ![Clear Error Log](../images/decisions/DR-0062-menu-clear.png) |

**Error log (2A).** New screens. The newest error comes first:

| An error that has ended | One that has not | Power lost during it |
|---|---|---|
| ![Ended](../images/decisions/DR-0062-ended.png) | ![Not ended](../images/decisions/DR-0062-now.png) | ![Power lost](../images/decisions/DR-0062-power-lost.png) |

| One with no length | No errors | Clear Error Log |
|---|---|---|
| ![One moment](../images/decisions/DR-0062-moment.png) | ![No errors](../images/decisions/DR-0062-none.png) | ![Confirmation](../images/decisions/DR-0062-confirm.png) |

- Turn clockwise for an older error, and back for a newer one. It stops at each end.
- Press to go back to the menu.
- An error with no length shows `At` in place of `From` and `To`, if it happened once.
- A time that is not known is shown as `not known`.
- On the confirmation, `[No]` is highlighted first. Both answers go back to the menu.
- The LEDs stay purple, as on the other screens that are opened from the menu.

**The list of option 2B**, for comparison. It has no room for the year, the end or the count:

![List](../images/decisions/DR-0062-list-alternative.png)

The web page and the command-line tool do not change.

## Why this option

- **On the screen,** the user needs no computer, and every coaster gets it with an ordinary update.
- **With its end and count,** an entry answers the question in the issue: a short fault can be told from a long one, and
  one that comes back from one that does not.
- **One error at a time** has room for all of that in whole words.
- **An area of its own** cannot fill up the settings or the consumption log.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | NVM-08 stays open, and short faults stay invisible |
| 1B. No end | A little simpler | It cannot tell a fault of a second from one of a day |
| 1C. Scale only | Smallest | Storage and clock faults are the hardest to notice, and would still be lost |
| 2B. A list | Six errors at a glance | No year, end or count, and short names |
| 2C. By USB | Easy to copy into an issue | The application has no USB yet. That is a larger change, and belongs with NVM-10. The entries can be sent that way later |
| 3B. One time | Smaller entries | No count, so repeated errors need an entry each |
| 4B. 1000 entries | Months of frequent errors | Paging through them on this screen is slow, and the screen would have to wait for flash |
| 4C. In the settings area | No new area | The area has 8 KB. Errors would wear and fill the pages that hold the calibration |
| 5B. One entry a day | At most eight new entries a day | Two separate faults on one day look like one |
| 5C. No limit | Every time is kept | A loose wire would push out everything else within minutes, and wear the flash |
| 6B. With the logged data | No new menu item | The user would lose the drinks to clear the errors |
| 6C. No clearing | Simplest | After a repair, old errors get in the way |
| Use the log format of the consumption log | Already there | An error that repeats for days adds a record each time, which would push out the other errors |

## Consequences

- `smartcoaster-core` gets a module `storage::error_log`, a screen and an application state. The placeholder in
  `log_config.rs` is removed.
- Static RAM grows by about 2 KB of 264 KB.
- The bootloader's memory layout file changes, but not what the bootloader does. Coasters keep their old one.
- The test images get a command that lists the entries, so that tests need not read them from the screen.
- `cargo xtask on-target` erases the error log as well.
- No new dependencies. The update protocol and the host tools do not change.

## Benefits

- The user can look up faults that they did not see, and say when they happened when they report them.
- Faults of the clock and the storage become visible for the first time.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| An error that comes back a little more than an hour after each time fills the log in about four days | Unlikely, minor | The newest 100 are kept. They show the pattern |
| A single failed display transfer or reading looks alarming | Possible, minor | The entry shows that it happened once, and for how long |
| The flash fails, so the error cannot be stored | Unlikely | It can be read until the power is turned off |
| The flash area is not empty on some coaster | Very unlikely | Entries have a checksum. An area that cannot be read is erased |
| More flash writes delay other tasks | Possible, minor | A write is as short as that of a setting, and there are few |

## Verification

Written first, and seen to fail:

| Test | Requirement |
|---|---|
| UT-ERR, new: grouping within an hour, count, order, more than 100 entries, clear, times before the clock is read, unknown ends after a restart, unknown kinds of error, how often an entry is stored | NVM-08 |
| CT-STO: entries survive a restart; power lost at every flash operation while storing and clearing; area not empty or not readable; storage that fails; an entry that repeats for a long time does not push out others | NVM-08 |
| CT-STO: settings and a consumption log written with the old layout are unchanged at the same addresses after a start with the new one, and are still read | NVM-02 |
| CT-WGH, CT-RTC, CT-APP: each error in the table above is logged, and its end | NVM-08 |
| UI-MENU, UI-SET: reference images of the menu, the error log and the confirmation | NVM-08, SET-03 |
| SIM-ERR: a scale fault and a clock fault are read on the screen after a restart, then cleared through the menu | NVM-08 |

**On the test coaster:** a scale fault and a clock fault from the test commands, a restart, and the entries afterwards.
Also an update from firmware without the error log, to check that settings and history are kept.

**Not tested on a coaster:** a real display or flash failure, and a loss of power, because power cannot be switched yet.

## Changes to grounding documents

The diffs use the proposed options. They are applied after approval.

**Requirements**, section 8:

```diff
-| NVM-08 | The device shall keep an error log. | Planned | TN: NVM. A placeholder in `log_config.rs` panics if used. |
+| NVM-08 | The device shall keep a log of scale, clock, display and storage errors that survives a power cycle and a firmware update. It shall hold at least the last 100. The user shall be able to read it on the coaster, and to clear it after confirming; the default choice shall be "No". | Implemented | `CORE/storage/error_log`, `settings_screens/error_log.rs` |
```

**Architecture**, section 4, 6.1, and a new section 6.4:

```diff
-| `0x10412000` | `0x10DF6000` | About 9.9 MB | Unused |
+| `0x10412000` | `0x10DF2000` | About 9.9 MB | Unused |
+| `0x10DF2000` | `0x10DF6000` | 16 KB | Error log |
```

```diff
-Settings and the log are outside both firmware partitions, so an update does not change them.
+Settings and the logs are outside both firmware partitions, so an update does not change them.
```

```diff
+### 6.4 Error log
+
+Any task reports the start and end of an error to `ERROR_LOG`, which does not wait. It holds the newest 100 entries in RAM,
+and the storage task writes the changed ones to flash after each pass over the other queues. The screen reads the RAM.
+
+An entry has the kind of error, the first and last time, and how often it happened. The same error again within an hour
+adds to its entry. The hour is measured with the processor's timer. The start and first end are stored at once, and later
+changes at most every 10 minutes.
+
+In flash, entries are key/value pairs in `sequential_storage::map`. The key is the entry's number modulo 100, so a new entry
+replaces the oldest. Key 100 holds the number of the newest entry that the user has cleared. The numbers of the kinds of
+error are part of the stored format: add new ones at the end.
```

Section 7.2 gets the state `ErrorLog`, opened from the settings and left with the button. Section 10:

```diff
-  - Display, clock and storage errors are logged, and the device carries on.
+  - Display, clock and storage errors are logged, and the device carries on.
+  - Errors that the user may want to know about also go to the error log (section 6.4).
```

**UI specification**, section 6.1, and a new section 7.8 with the pictures and rules from "User interface" above:

```diff
 | | Heap Status | Action | Heap screen (7.5) | |
+| | Error Log | Action | Error log screen (7.8) | |
+| | Clear Error Log | Action | Confirmation screen (7.3) | |
```

Section 3 gets the screen "Error log", and section 7.3 says that the same screen is shown before clearing the error log.

**Verification plan**: UT-ERR in section 3.2, the new cases above in sections 3.3 to 3.5, this command in section 4.2:

```diff
+| `errors` | List the entries of the error log, the newest first |
```

and in section 9:

```diff
+| NVM-08 | UT-ERR, CT-STO, CT-WGH, CT-RTC, CT-APP, UI-SET, SIM-ERR | HT-16 |
```

## Amendment: store the start of a repeat at once

| | |
|---|---|
| **Status** | Proposed. The developer chose on 2027-01-01 to store the start of a repeat at once. The limit for more repeats, below, is new |
| **Date proposed** | 2027-01-01 |
| **Approved by** | |

### Context

An error that came back within 10 minutes of the last save was not stored until those 10 minutes were over. If the power
was lost meanwhile, the log showed the end of the time before, as if the error had not come back.

### Decision

- **When an error comes back and the flash says that it has ended,** the entry is stored at once. If the power is then lost,
  its end is shown as not known.
- **While the flash already says that it lasts,** more repeats and ends are stored at most every 10 minutes, as before.

```mermaid
flowchart LR
    s1["Starts"] -- "stored at once" --> e1["Ends"]
    e1 -- "stored at once,<br/>the first time" --> s2["Comes back"]
    s2 -- "stored at once" --> more["Ends and<br/>comes back again"]
    more -- "stored after<br/>10 minutes" --> e2["Flash says ended,<br/>or still lasts"]
    e2 -- "if it says ended" --> s2
```

### Alternatives considered

- **Store every repeat at once.** The count would always be right. But a loose wire can make the scale fail twice a second.
  That is about 170,000 writes a day, and each sector of the log would reach 100,000 erases in about a year.
- **Keep it as it was,** and describe it. The log would sometimes show an end that is wrong.

### Consequences

- If the power is lost, the count can miss the repeats of up to the last 10 minutes.
- If the power is lost within 10 minutes after a repeated error has ended, its end can be shown as not known.
- A repeat that is over before the storage task runs still waits up to 10 minutes. This is always so for errors with no
  length, such as `Setting not saved`. If the power is lost first, the log shows the time and count from before it.
- **Wear:** up to two writes for each kind of error every 10 minutes, in place of one. If all eight errors repeated without a
  pause, each sector would be erased about four times a day. That is more than 60 years for 100,000 erases.
- The stored format and the screens do not change.

### Verification

CT-STO, seen to fail first: power lost during the first and a later repeat. Also an error that comes back while its end is
being stored, and one that repeats twice a second for an hour, which must not write more than the limit. An earlier test
expected that no repeat is stored at once. It now expects that the first one is.

### Changes to grounding documents

**Architecture**, section 6.4:

```diff
-adds to its entry. The hour is measured with the processor's timer. The start and first end are stored at once, and later
-changes at most every 10 minutes.
+adds to its entry. The hour is measured with the processor's timer. The start and first end are stored at once. So is the
+start of a repeat, if the flash says that the error has ended. Other changes are stored at most every 10 minutes.
```
