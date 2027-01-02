# DR-0072: Test the rates, midnight and the history on a real coaster

| | |
|---|---|
| **Status** | Approved, with an amendment that is also approved: [clear the history in the executor of the storage task](#amendment-clear-the-history-in-the-executor-of-the-storage-task) |
| **Date proposed** | 2027-01-01 |
| **Approved by** | Paul Hampson, 2027-01-01 |
| **Requirements** | MON-05 to MON-08, TGT-01, TGT-04 to TGT-06, NVM-03, NVM-04 and SET-10. No status changes |
| **Related** | Extends [DR-0054](DR-0054-on-target-test-program.md) and [DR-0065](DR-0065-scale-calibration-and-drink-cycle-tests.md). Closes [OI-0023](../OPEN_ITEMS.md). No new dependencies |

## Context

The on-target test program has HT-01 to HT-04. The verification plan describes three more that depend on the clock and the
history: rates and targets (HT-05), midnight (HT-06) and the history log (HT-12). Three things are in the way:

- **HT-12 must fill a 2 MB log.** An earlier trial that wrote many records ended with "the connection closed" (OI-0023).
- **The tests must set the clock,** and put it right afterwards.
- **The history of earlier tests stays** on the coaster, and would change the figures.

### What a trial on the test coaster showed

Throwaway versions of the three tests ran twice on 2027-01-01. A reset by the debug probe stood in for a power cut.

| | Result |
|---|---|
| HT-05 | All figures were right. 105 s |
| HT-06 | The screen showed 0 ml 36.3 s after midnight, in both runs. 84 s |
| Writing 44,000 records, in the executor of the storage task | 565 s. No errors |
| What was left | The newest 43,490, which is 30.2 days, with none missing. The oldest were gone |
| Reading them all back with `log dump` | 22 s. No errors |
| Restart with a full log | 1.6 s to the wait screen |
| Clearing a full log through the menu | About 32 s. The screen and the commands went on, but a changed setting was stored only at the end |

- **The connection never closed.** The computer sends a command again after 1 s without a reply. While the coaster is
  busy, it has no room for the third repeat. The write then times out after 0.1 s, and the test program took any write
  error for a closed connection. The times of all four failures fit. With this put right, commands of 4.5 s were answered.
- **Long work with the log in the high-priority tasks is still bad.** `log fill` and `log count` run there. After 3 to 4 s
  the coaster reported `Scale reading failed`, because the scale's readings could not get through. Released firmware has
  no such commands.
- **The time is 1970-01-01 for the first second after a start,** until the application reads the clock chip. HT-04 asks for
  the time in that second, so its check for a near midnight does nothing today.

## Decision

Add HT-05, HT-06 and HT-12, let `log fill` write in the executor of the storage task, and correct the handling of slow
commands in the test program.

**1. Each of the three tests** sets the clock to a day in June 2030, clears the history, stores a calibration and
restarts. At its end, also if its checks fail, it puts the clock right and clears the history again. If the test has to be
stopped, for example after a panic, the clock stays wrong. The next test that needs the time sets it itself.

**2. HT-05, rates and targets.** Injected loads make two drinks, and the clock is moved on between them.

```mermaid
flowchart LR
    a["10:10<br/>150 ml"] --> b["10:50<br/>200 ml"] --> c["11:30<br/>first drink leaves<br/>the last hour"] --> d["Restart"] --> e["Hourly target<br/>250, then 300"] --> f["Daily target<br/>and time changed"] --> g["After the target time,<br/>and target reached"]
```

At each step the test works out the total, last-hour figure, day average and required rate itself, and compares them
with `status`. The amounts may be 0.2 ml off for each drink. The rates may be up to 62 s old, as the coaster works them
out once a minute.

**3. HT-06, midnight.** 150 ml are drunk at 22:00. The clock is set to 23:59:50. The total must still be 150 ml 2 s before
midnight. Within 60 s of midnight, and 2 s more for the clock's whole seconds and the drawing, the screen must match
`layout-2-zero.png`. That existing reference image shows a total, average and target of 0, so the daily target is set to 0.
Then 100 ml are drunk, and must be the new day's total, also after a restart.

**4. HT-12, history.**

```mermaid
flowchart LR
    a["Write 44,000 records,<br/>a minute apart"] --> b["Drink 100 ml"] --> c["Read all back"] --> d["Menu: clear,<br/>keep No"] --> e["Read again:<br/>all there"] --> f["Menu: clear,<br/>choose Yes"] --> g["Records and<br/>total are gone"]
```

It fails if a record is missing between the oldest and the newest, if the first one written is still there, or if they
span less than 28 days. The coaster's own records, one a minute and one for the drink, must be there too.

**5. `log fill <n> [time]`.** The new argument is the time of the last record. The test writes 100 at a time, so an error
or the time limit stops it early. A small task in the test image does the writing, with the same priority as the storage
task.

**6. Slow commands.** A write that times out no longer counts as a closed connection. On a real coaster, the program waits
up to 60 s for the reply to a `log` command before it repeats it. `log dump` no longer counts the records first if more
are asked for than the log can hold.

**7. HT-04** waits until the coaster knows the time before it looks for a near midnight.

## User interface

Coaster users will see no difference. Developers see three more tests:

```text
$ cargo xtask on-target --list
HT-01 Start-up (SYS-01)
HT-02 Real scale (WGH-01, SYS-01)
HT-03 Calibration (WGH-02, WGH-03, WGH-04)
HT-04 Drink cycle (MON-01, MON-02, MON-03, MON-04, SYS-09)
HT-05 Rates and targets (MON-06, MON-07, MON-08, TGT-01, TGT-04, TGT-05, TGT-06)
HT-06 Midnight (MON-05)
HT-12 History (NVM-03, NVM-04, SET-10)
```

Now, a run ends after HT-04. After, with example figures:

```text
HT-05 Rates and targets: passed in 105.2 s
  28 figures compared, at most 0.1 from what the test worked out
HT-06 Midnight: passed in 84.3 s
  the screen shows 0 ml 36.3 s after midnight
HT-12 History: passed in 650.0 s
  44000 records written in 565 s. The newest 43490 are left, 30.2 days, with none missing
  clearing them took 32 s
7 passed, 0 failed
```

A failure looks as before, for example:

```text
HT-05 Rates and targets: FAILED in 75.3 s
  after a restart: last-hour is 350.0, not 200.0
```

## Why this option

- All records are written and read by the coaster's own code, on its real flash.
- A fixed day far from today keeps real records and test records apart.
- All three tests also run on the simulated coaster in CI, in about a second each.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | The real clock, and a full log on real flash, stay untested |
| Write the full log with the debug probe | About 20 s, not 9 minutes | The coaster's own writing and overwriting would not be tested for a whole log, and the test program would need to know the stored format |
| Leave `log fill` in the high-priority tasks, with short pauses | No extra task | It would still hold up the scale and display for most of the time |
| Send `log fill` through the storage task's normal queue | Nothing special in the test image | The queue is emptied 5 times a second and holds 7. 44,000 records would take about 20 minutes |
| A smaller log in the test image | Fast | It would not be the log that users have |
| Wait for real hours to pass | No clock changes | Hours for each run |
| Check HT-06 with `status` only | Simpler | The plan asks for the screen |

## Consequences

- A full on-target run takes about 18 minutes, not 4. `--only` still runs one test.
- HT-12 erases each sector of the history once or twice in a run. Flash of this kind is usually rated for 100,000 erases.
- The test image gets one more task. The release firmware does not change.
- Coasters in use, stored data and the update protocol do not change.

## Benefits

- Midnight, rates and a full log are proven on the real clock chip and flash.
- OI-0023 is settled, and a slow command can no longer look like a lost connection.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A lost `log` command is noticed only after 60 s | Unlikely, minor. USB repeats damaged packets itself | The test then fails, and says which command had no reply |
| The clock of the test coaster stays wrong after a stopped test | Possible, minor | The tests do not depend on the real date |
| HT-12 makes runs so long that people skip it | Possible, moderate | `--only` for work on one test. The release gate will need all of them |
| A change to the size of the log breaks HT-12 | Certain when it happens, minor | The test takes the size from the firmware's own constants |

## Verification

Tests come first, and are seen to fail:

| Test | What it shows |
|---|---|
| A port that takes no more data | The command times out, and is not reported as a closed connection |
| SIM-CLI, extended | `log fill` with a time, wrong arguments, and `log dump` with more than the log can hold |
| Tests of the record check in HT-12, on made-up records | A missing record, the oldest record still there, too few days and a missing drink each fail |
| Tests of the figures in HT-05 | Each figure fails just outside its limits |
| Evidence | A long reply is shortened in `commands.txt` |
| SIM-OT | All seven tests pass on the simulated coaster |

Faults are also put into the firmware on purpose, such as a total that is not reset, to see HT-05, HT-06 and HT-12 fail.

On the test coaster, with the final build: all seven tests.

Also: all other tests, format, lint, all firmware builds, size and coverage checks, and a comparison of the release `.bin`
files with those of `main`.

**Will not be tested:** real loss of power, because it cannot be switched yet. Real time passing for hours or days, because
the clock is moved on. Other coasters.

## Changes to grounding documents

Applied after approval. REQUIREMENTS.md, ARCHITECTURE.md and UI_SPECIFICATION.md do not change.

````diff
diff --git a/docs/OPEN_ITEMS.md b/docs/OPEN_ITEMS.md
index 6daeb67..7fe0c03 100644
--- a/docs/OPEN_ITEMS.md
+++ b/docs/OPEN_ITEMS.md
@@ -29,7 +29,7 @@ IDs always increase and are never reused. Closed items stay in the table.
 | OI-0020 | A saved daily target time of 00:00 has always passed, so the whole target is due all day. Should 00:00 mean the end of the day instead? See [DR-0039](decisions/DR-0039-default-daily-target-time.md). | Open | 2026-12-31 | | |
 | OI-0021 | The clock and the log hold local time. After a change for daylight saving time, the last-hour figure is wrong for up to an hour, and a change across midnight starts a new total. When time zones are added (TIM-03, TIM-04), should the log be recorded in UTC? Records from before hold local time and need a plan. See [DR-0046](decisions/DR-0046-restore-the-whole-days-total.md), Amendment 2. | Open | 2026-12-31 | | |
 | OI-0022 | If the clock is corrected back across midnight by a few seconds, the new day starts twice, and a drink in between disappears from the total until a restart. When a computer can send the time, how should this be avoided? One way is not to correct the clock close to midnight. See [DR-0046](decisions/DR-0046-restore-the-whole-days-total.md), Amendment 2. | Open | 2026-12-31 | | |
-| OI-0023 | On a coaster, `log fill 20` sent again and again for about 105 s ended with the USB connection closed, and made display writes fail many times. The command writes flash in the high-priority tasks, so it holds up the others. HT-12 needs to fill the whole log. Find out why the connection closed, and whether the storage task should do the writing. | Open | 2027-01-01 | | |
+| OI-0023 | On a coaster, `log fill 20` sent again and again for about 105 s ended with the USB connection closed, and made display writes fail many times. The command writes flash in the high-priority tasks, so it holds up the others. HT-12 needs to fill the whole log. Find out why the connection closed, and whether the storage task should do the writing. | Closed | 2027-01-01 | 2027-01-01 | The connection did not close. The computer sends a command again after 1 s. The coaster has no room for the third repeat, and the test program took the time-out of that write for a closed connection. With this put right, commands of 4.5 s were answered. They still held up the scale, which was reported as a fault, so the writing now runs in the executor of the storage task. 44,000 records in a row were written that way without an error ([DR-0072](decisions/DR-0072-rates-midnight-and-history-tests.md)). |
 | OI-0025 | A large drink waits for an answer before it is counted (MON-11). What happens to it at midnight, when the power is lost, when the button opens another screen, or when the vessel is moved again before the answer? See the [roadmap](ROADMAP.md). | Open | 2027-01-01 | | |
 | OI-0026 | Streaks (TGT-09) need rules. Does a day with the coaster off end a streak? Which target counts if it was changed during the day, also with a target for today only (TGT-10)? Which hours count in hourly mode, as nobody drinks at night? See the [roadmap](ROADMAP.md). | Open | 2027-01-01 | | |
 | OI-0027 | A serial port can normally be used by only one program at a time, so the web dashboard (HOST-10) and the MQTT bridge (HOST-11) could not use the coaster together. Is that acceptable, or should the coaster offer a port for each? See the [roadmap](ROADMAP.md). | Open | 2027-01-01 | | |
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
index d3e0af7..cbc39f1 100644
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -3,7 +3,7 @@
 How the firmware, host tools and web page are verified against [REQUIREMENTS.md](REQUIREMENTS.md).
 
 - **Status:** partly built. The off-device layers run in CI. The test image and the on-target test program are built too,
-  with the on-target tests HT-01 to HT-04. The other on-target tests, the report and the release gate are not built yet.
+  with the on-target tests HT-01 to HT-06 and HT-12. The other on-target tests, the report and the release gate are not built yet.
 - **Off device:** four layers of automated tests that run in CI on every pull request.
 - **On target:** automated tests on a real coaster, connected by SWD and USB. A person starts them, and they produce a
   test report. A firmware release is published only if a CI check accepts that report.
@@ -259,7 +259,8 @@ a CRC-16 of the line, up to the space before the `*`. It is CRC-16/IBM-3740, in
 
 - Requests are at most 128 characters and reply lines at most 160. The host waits for the
   final line before sending the next request.
-- If no final line arrives within 1 second, the host sends the same line again. If the same request
+- If nothing arrives for 1 second, the host sends the same line again. Commands that read or write the
+  history can take longer, so on a real coaster the host waits up to 60 seconds for those. If the same request
   arrives twice, the coaster repeats the final line and does not carry out the command again. A command that only reads
   is carried out again, because its reply can be too long to store. USB does not lose characters while interrupts are off
   for a flash erase, but replies are delayed, and one can be lost if the connection drops.
@@ -288,9 +289,9 @@ a CRC-16 of the line, up to the space before the `*`. It is CRC-16/IBM-3740, in
 | `fault scale\|rtc on\|off` | Make the scale or clock driver return errors |
 | `rtc get\|set <ISO date-time>` | Read or set the clock chip |
 | `setting get\|set <name> [value]` | Read or write a stored setting: `led-brightness`, `display-brightness`, `display-timeout`, `layout`, `empty-limit`, `target-type`, `target-daily`, `target-hourly`, `target-time`, `tare`, `gradient` or `noise-bits` |
-| `log count\|dump <n>\|clear` | Inspect or clear the consumption history |
+| `log count\|dump <n>\|clear` | Inspect or clear the consumption history. On a real coaster with a full history, `count` holds up the other tasks for about 3 s, which shows as a scale error. `dump` does not, if `n` is more than the history can hold |
 | `errors` | List the entries of the error log, the newest first |
-| `log fill <n>` | Write `n` generated records, to test a full log quickly |
+| `log fill <n> [ISO date-time]` | Write `n` generated records without a drink, one minute apart. The last one has this time, or the present time if it is left out. The executor of the storage task writes them, so the scale, LEDs and input go on |
 | `display info` | Frame number, display on or off, contrast |
 | `display dump` | Send the current frame (section 5) |
 | `led get` | The last 12 colours sent to the LEDs |
@@ -424,8 +425,10 @@ flowchart LR
 - **Clean-up is automatic.** Before each test the program restores a known state: default settings, no faults, inputs let
   go, the real scale. It resets the coaster with the probe, which does all of this except the settings. For those, it
   erases the settings area (8 KB at `0x10FFE000`) while the processor is halted. The history stays, so a test compares
-  totals with the one at its start. A panic in a test is caught, recorded as a failure, and the run continues.
+  totals with the one at its start, or clears the history. A test that sets the clock puts it right at its end, also if
+  its checks fail. A panic in a test is caught, recorded as a failure, and the run continues.
 - **Measured values:** a test can add lines with what it measured to the output and to the JUnit file.
+- **Long replies:** `commands.txt` keeps only the first and last lines of a reply of more than 200 lines.
 - **No old screens.** Before each reset the program overwrites `DISPLAY_MIRROR` and the marks of both logs in RAM. RAM
   keeps its contents through a reset, so a test could otherwise accept a screen from before it.
 - **Shared code.** Message, log and settings types, reference images and image comparison come from the same crates as the
@@ -487,14 +490,14 @@ fails the test, even if its own checks pass.
 | HT-02 | Real scale | For 60 s at rest, then 60 s in which settings are saved all the time: readings arrive at least 4 times per second; with no load they stay within 2.5 g of the middle one, except for at most 1% false readings, more than 10 g away; no driver errors; the scale's clock line is never high for more than 60 µs |
 | HT-03 | Calibration | Following the screens with injected loads gives a 500 g reading within 1 g, and it survives a reset |
 | HT-04 | Drink cycle | Place 400 g, lift, replace at 250 g: total rises by 150 ml. Refill leaves it unchanged. A 9 g change while the vessel stands on the coaster is ignored |
-| HT-05 | Rates and targets | Day average, last-hour figure and both target types match values calculated by the test |
-| HT-06 | Midnight | Clock set to 23:59:50; the total resets and the screen shows it within 60 s |
+| HT-05 | Rates and targets | Day average, last-hour figure and both target types match values calculated by the test, with the clock moved on between drinks. A new target counts at once. The total and last-hour figure survive a reset |
+| HT-06 | Midnight | Clock set to 23:59:50; the total resets, and the screen shows it within 60 s of midnight, with 2 s more for the clock's whole seconds and the drawing. The first drink of the new day counts alone, also after a reset |
 | HT-07 | Monitoring layouts | Each of the five layouts matches its reference image; the choice survives a reset |
 | HT-08 | Input | 200 encoder steps in each direction and 100 presses, at normal and fast speeds: none lost at normal speed, no panic at any speed, and each step at normal speed is on the screen within 200 ms |
 | HT-09 | Menu | Every item is reached with the encoder and matches its reference image |
 | HT-10 | Settings | Every setting is changed through the screens, takes effect, and survives a reset |
 | HT-11 | Date and time | Setting them through the screens changes the clock chip; time keeps running across a reset |
-| HT-12 | History | Fill the log past its limit; the oldest records go, the rest read back; clearing asks first and defaults to "No" |
+| HT-12 | History | Fill the log past its limit; the oldest records go, and the rest read back with none missing, for at least 28 days. There is a record of each minute while it fills, and one of a drink. Clearing asks first and defaults to "No"; after "Yes" the records and the total are gone |
 | HT-13 | Monitoring during settings | 10 minutes in the menu with drinks injected; totals are right and input still works |
 | HT-14 | Display timeout | With a 5-minute timeout the monitoring screen blanks at 5 minutes ± 5 s, and wakes on input, which does nothing else, and when a vessel is lifted |
 | HT-15 | LEDs | The colours sent match the state and thresholds, to within one step; 240 ± 24 updates per second, including during a 60-second log read |
````

## Amendment: clear the history in the executor of the storage task

*Status: Approved by Paul Hampson, 2027-01-02. Proposed on the same day.*

**What was found.** In a run of all 12 tests on the test coaster, HT-06 failed because the coaster had logged
`Display flush failed`. What HT-06 itself checks was right. The error came while the test command `log clear` ran.

This record moved `log fill` out of the high-priority tasks, but not `log clear`. That command looks at all 512 sectors of
the history, which takes about 0.5 s even when they are empty. In that time only the other high-priority tasks get a turn.
A write to the display that is under way is held up, and fails after its limit of 50 ms.

Trials on the test coaster turned the encoder while the history was cleared, and counted the clears with a failed display
write:

| | `log clear` as it is now | With this change (prototype) |
|---|---|---|
| First trial | 4 of 120 | 0 of 120 |
| Second trial | 5 of 300 | 0 of 300 |
| Second trial, the same steps without a clear | 0 of 300 | 0 of 300 |

If the change made no difference, a result of 9 to 0 would come up about once in 500 times.

**This is not a fault that users can meet.** Released firmware has no test commands, and the menu clears the history in
the storage task.

**Decision.** `log clear` runs in the executor of the storage task, in the small task of the test image that already does
the writing for `log fill`. The command answers when the history is empty, as now. Its name, its reply and the three
tests do not change.

**User interface.** Nothing changes on the coaster, in the web page or in the output of the tools.

| Alternative | Why it was not adopted |
|---|---|
| Do nothing, and run the tests again when it happens | Tests that clear the history would fail now and then, for no fault of the firmware |
| Let the tests accept this error | A real fault of the display would be hidden too |
| A longer limit for writes to the display | It would change the released firmware to suit a test command |
| Short waits between the sectors, in the high-priority tasks | The loop is shared with the released firmware, which clears the error log with it. Each piece of work with the flash would still hold up the display |
| Clear it as the menu does, with an entry in the storage task's queue | The queue does not tell the command when the clear has ended, or if it failed. HT-12 already tests the menu's way |

**Consequences.** `log clear` takes about 0.6 s instead of 0.5 s on an empty history. The release firmware, stored data and
the update protocol do not change.

**Risks.** A rate of less than about 1% could be left and not show in 420 clears. If the error comes back, the test still
fails and says so. `log count` also still runs in the high-priority tasks. The verification plan says so, and no on-target
test uses it.

**Test first:** a test of the command on its own, while the storage task's executor gets no turn. `log clear` must not touch
the storage and must not answer until that executor runs. It fails today, because the command does the work itself. Then
all other tests, and all 12 tests on the test coaster with the final build.

**Changes to grounding documents,** applied after approval, in the table of commands in VERIFICATION_PLAN.md:

```diff
-| `log count\|dump <n>\|clear` | Inspect or clear the consumption history. On a real coaster with a full history, `count` holds up the other tasks for about 3 s, which shows as a scale error. `dump` does not, if `n` is more than the history can hold |
+| `log count\|dump <n>\|clear` | Inspect or clear the consumption history. On a real coaster with a full history, `count` holds up the other tasks for about 3 s, which shows as a scale error. `dump` does not, if `n` is more than the history can hold. The executor of the storage task does the clearing, so the display goes on |
```
