# DR-0065: Test the scale, calibration and a drink cycle on a real coaster

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2027-01-01 |
| **Approved by** | Paul Hampson, 2027-01-01 |
| **Requirements** | WGH-01 to WGH-04, MON-01 to MON-04, SYS-01 and SYS-09. No status changes |
| **Related** | Extends [DR-0054](DR-0054-on-target-test-program.md). Closes [OI-0012](../OPEN_ITEMS.md), adds OI-0023, touches OI-0018 and OI-0019. The false readings are [#126](https://github.com/paulhampson/smart-coaster-fw/issues/126). No new dependencies |

## Context

The on-target test program has one test, HT-01. The verification plan describes the next three: the real scale (HT-02),
calibration (HT-03) and a drink cycle (HT-04). Three things are missing:

- **HT-02 needs the scale's raw readings.** No test command gives them, and a run erases the calibration.
- **HT-02 needs a noise limit.** The plan says "the agreed limit", but none was agreed.
- **HT-03 and HT-04 change settings and restart the coaster.** The program can do neither cleanly yet.

OI-0012 also asks whether writing flash can spoil a scale reading.

### What a trial on the test coaster showed

A throwaway build ran on 2027-01-01, with nothing on the coaster. A reset by the debug probe stood in for a power cut.
Grams below use the calibration that was on this coaster before: 0.61 g for 128 counts. No known mass was placed.

| | At rest, 180 s | Saving settings all the time, 243 s |
|---|---|---|
| Readings | 722, exactly 4.00 per second | 972, exactly 4.00 per second |
| Driver errors | 0 | 0 |
| Standard deviation | 60 counts, 0.3 g | 61 counts, 0.3 g |
| Furthest from the average, without false readings | 185 counts, 0.9 g | 214 counts, 1.0 g |
| False readings, more than 10 g away | **2** | **0** |
| Longest time that the clock line was high | 22 µs | 22 µs, with 1,117 settings saved |

- **Flash work does not spoil readings.** The chip resets if its clock line is high for more than 60 µs. The storage
  task runs at a lower priority than the scale. Once a reading has begun, its steps run without a pause, because the
  timer they wait for is always behind. Flash work can therefore only delay the start of a reading. The longest wait for
  the start was 0.7 ms, against 0.2 ms at rest.
- **False readings have another cause.** The two were -1 and -524, near zero, where the others were about -384,900. Their
  clock times were normal. A likely cause is that the chip puts a new result in place just as the driver starts to read
  the old one. The driver reads 4 times a second, and the chip measures 10 times a second. In all measurements so far,
  4 readings in about 4,100 were false.
- **No false reading was taken as a vessel.** The coaster stayed in its wait state, and the total did not change.
- **Calibration and a drink cycle worked** with injected loads, and the calibration survived a reset.
- **`log fill`,** sent again and again, closed the USB connection after about 105 s. No test here uses it. It becomes
  OI-0023.

## Decision

Add HT-02, HT-03 and HT-04 to the on-target tests, with one new test command and a way to restart and to restore settings.

**1. HT-02, real scale.** It reads the real scale for 60 s at rest, then for 60 s while a setting is saved all the time.
It passes if, in each half:

| Check | Limit |
|---|---|
| Rate | At least 4 readings per second by the coaster's clock, give or take one measurement of the chip (100 ms) in the whole half. No reading is missing |
| Driver errors | None |
| Noise | Every reading is within **2.5 g** of the middle one, false readings aside. The drink monitor calls a weight stable if 4 readings are within 5 g of each other |
| False readings | More than 10 g from the middle one. **At most 1%**, which is 2 of about 240 |
| Clock line | Never high for more than 60 µs |
| Vessels | The coaster stays in its wait state. This needs a calibration, so the test first stores one that it works out from the scale's own readings |

The number of false readings is always shown. The fault itself is not fixed here. It is
[#126](https://github.com/paulhampson/smart-coaster-fw/issues/126). Once it is fixed, the limit becomes 0.

**2. HT-03, calibration.** It follows the menu to `Calibration` with the encoder and button, and compares each screen with
its reference image. It injects readings like those of the test coaster, with noise. Then it weighs 500 g in test mode,
restarts, and weighs again. Both must be within 1 g.

**3. HT-04, drink cycle.** It stores a calibration, restarts, and injects weights:

```mermaid
flowchart LR
    a["Place 400 g"] --> b["Lift"] --> c["Place 250 g<br/>total + 150 ml"] --> d["Lift"] --> e["Place 400 g<br/>total unchanged"] --> f["391 g, not lifted<br/>total unchanged"]
```

After each step it checks the state and the total. The total may be 0.5 ml off. A step that the coaster misses fails the
test and is not repeated, because OI-0019 asks whether that still happens. If midnight is near, the test first waits for
it to pass, because the total then starts again.

**4. A new test command,** `weight readings <n>`, only in the test image. It lists up to 32 readings of the scale's driver
with a number above `n`:

```text
> 21 weight readings 411
< 21 : number=412 ms=103250 counts=-384875 high-us=11 *....
< 21 : number=413 ms=103500 counts=error high-us=0 *....
< 21 ok *....
```

The clock line is timed by a thin layer around its pin, which a release does not have.

**5. Settings.** Before each test, the program erases the settings area while the processor is halted. That took up to
1.2 s. A test can restart the coaster without this, to check what survives.

## User interface

Coaster users will see no difference. Developers see more tests, and what they measured. Example figures:

```text
$ cargo xtask on-target --list
HT-01 Start-up (SYS-01)
HT-02 Real scale (WGH-01, SYS-01)
HT-03 Calibration (WGH-02, WGH-03, WGH-04)
HT-04 Drink cycle (MON-01, MON-02, MON-03, MON-04, SYS-09)
```

Now, a run prints one line for HT-01. After:

```text
HT-01 Start-up: passed in 5.1 s
HT-02 Real scale: passed in 140.2 s
  at rest: 4.00 readings per second, at most 0.9 g from the middle, 1 false of 241, clock line high for at most 18 us
  while saving: 4.00 readings per second, at most 1.0 g from the middle, 0 false of 241, clock line high for at most 22 us
HT-03 Calibration: passed in 34.0 s
  500 g gives 500.1 g, and 499.9 g after a restart
HT-04 Drink cycle: passed in 28.5 s
  total 150.0 ml higher after drinking 150 ml
4 passed, 0 failed
```

A failure is shown as before, with the measured values after it:

```text
HT-02 Real scale: FAILED in 75.3 s
  at rest: reading 412 is 3.1 g from the middle, more than 2.5 g
  at rest: 4.00 readings per second, at most 3.1 g from the middle, 0 false of 241, clock line high for at most 18 us
```

## Why this option

- The limits come from what the drink monitor needs and from measurements, not from a guess.
- HT-02 would notice if a later change let flash work interrupt a reading.
- Raw readings show faults that the coaster's own filtering hides.
- HT-03 and HT-04 also run on the simulated coaster in CI.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | The real scale stays untested |
| Fail HT-02 on any false reading | Strictest | It would fail by chance in about a third of the runs, until the fault is fixed |
| Leave HT-02 as an expected failure | The fault stays visible | It would also hide every other scale fault, and it would often pass |
| Fix the false readings first | HT-02 could be strict at once | It changes the released firmware, and needs its own record and tests |
| Read the weight in test mode | No new command | It needs a calibration, and shows no raw readings, errors or clock times |
| Log each reading | No new command | It changes the timing that is being measured |
| Put old settings back with commands | No flash access by the probe | A setting cannot be made "never set" again. If a test fails part-way, the old values may not come back |
| Erase the history too before each test | Every total starts at 0 | 2 MB takes too long for each test |

## Consequences

- The test image uses about 400 bytes more RAM. The release `.bin` files stay the same, byte for byte.
- A full on-target run takes about 4 minutes, not 30 seconds.
- Coasters in use, stored data and the update protocol do not change.

## Benefits

- Calibration and drink detection are proven on the real processor, flash and timing.
- OI-0012 is settled.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| HT-02 fails by chance, because of false readings | About 1 run in 280 at the average rate so far, and 1 in 17 if all runs were as bad as the trial at rest. Minor | The count is shown. The limit goes to 0 when the fault is fixed |
| A movement near the coaster makes HT-02 fail | Possible, minor | The plan says to keep it still |
| Another coaster has a load cell with a different scale | Possible, minor | The grams use the 0.61 g for 128 counts of the test coaster, which the code says |
| Erasing flash with the probe upsets the flash chip (OI-0018) | Unlikely, moderate | It is done only while the processor is halted, and a reset follows. It worked 4 times in the trial |
| HT-04 misses a step (OI-0019) | Possible. It would be a real fault | Run it 10 times on the coaster. Report each miss |

## Verification

Tests come first, and are seen to fail:

| Test | What it shows |
|---|---|
| Component tests of the recorded readings | Order, numbers, a full list, errors, the longest high time of the clock line, and that a replaced weight does not hide the real one |
| SIM-CLI, extended | `weight readings`, and wrong arguments |
| Tests of the checks in HT-02, on made-up readings | Each limit fails just above it and passes just below it: rate, a missing reading, an error, noise, false readings and the clock line |
| Tests of the runner and evidence | Measured values are shown, and are in the JUnit file. A restart keeps the settings, and a new test does not |
| SIM-OT | HT-01 to HT-04 pass on the simulated coaster |

On the test coaster, with the final build: all four tests, then HT-04 ten times.

Also: all other tests, format, lint, all firmware builds, size and coverage checks, and a byte comparison of the release
`.bin` files with those of `main`.

**Will not be tested:** a real mass on the scale, because nobody is at the coaster. Real loss of power, because it cannot
be switched yet. Other coasters.

## Changes to grounding documents

Applied after approval. REQUIREMENTS.md, ARCHITECTURE.md and UI_SPECIFICATION.md do not change.

````diff
diff --git a/docs/OPEN_ITEMS.md b/docs/OPEN_ITEMS.md
index 7a51e29..f58391f 100644
--- a/docs/OPEN_ITEMS.md
+++ b/docs/OPEN_ITEMS.md
@@ -18,7 +18,7 @@ IDs always increase and are never reused. Closed items stay in the table.
 | OI-0009 | Turning the encoder back on the first monitoring layout relies on subtraction wrapping round, as in OI-0008. The released firmware is built that way and works. A computer test build panics instead, so no test covers it. Use an explicit wrapping subtraction. The About screen did the same until [DR-0047](decisions/DR-0047-version-numbering.md). | Open | 2026-12-30 | | |
 | OI-0010 | `DISPLAY_MIRROR` has not been read from a coaster. Check that a debug probe finds it by name in the release image and reads complete frames while the firmware runs (verification plan, section 5). | Closed | 2026-12-30 | 2026-12-30 | Tried on a coaster with a release build. The probe finds it by name and reads whole frames while the firmware runs ([DR-0020](decisions/DR-0020-encoder-input-override.md)). |
 | OI-0011 | The bootloader with the download loop in `smartcoaster-bootloader-core` has not been run on a coaster. Install firmware over USB with it, and try a damaged image, before a bootloader is released (verification plan, RT-03 to RT-06). | Open | 2026-12-30 | | |
-| OI-0012 | A flash write or erase turns interrupts off. If that happens while a scale reading is being clocked out, the clock line could stay high for more than 60 µs, which resets the HX711 and gives one wrong reading. Check on a coaster whether this happens, and whether it is ever taken as a vessel being moved. On 2026-12-31, one reading in 785 on the test coaster was -1. Its cause is not known. In a later run with an untouched coaster it was one in 811, and none in 811 with the LED code of [DR-0055](decisions/DR-0055-smoother-leds-at-low-brightness.md). Calibration leaves such readings out ([DR-0038](decisions/DR-0038-refuse-bad-calibration-measurements.md)). | Open | 2026-12-30 | | |
+| OI-0012 | A flash write or erase turns interrupts off. If that happens while a scale reading is being clocked out, the clock line could stay high for more than 60 µs, which resets the HX711 and gives one wrong reading. Check on a coaster whether this happens, and whether it is ever taken as a vessel being moved. On 2026-12-31, one reading in 785 on the test coaster was -1. Its cause is not known. In a later run with an untouched coaster it was one in 811, and none in 811 with the LED code of [DR-0055](decisions/DR-0055-smoother-leds-at-low-brightness.md). Calibration leaves such readings out ([DR-0038](decisions/DR-0038-refuse-bad-calibration-measurements.md)). | Closed | 2026-12-30 | 2027-01-01 | It does not happen. In 972 readings with 1,117 settings saved meanwhile, the clock line was never high for more than 22 µs, and no reading was false. The steps of a reading run without a pause in an interrupt that the storage task cannot interrupt, so flash work can only delay the start of a reading. At rest, 2 readings in 722 were false, with normal clock times, so they have another cause. Neither was taken as a vessel. HT-02 checks the clock times from now on ([DR-0065](decisions/DR-0065-scale-calibration-and-drink-cycle-tests.md)). |
 | OI-0013 | SIM-SOAK keeps each visit to the menu short, makes at most about two monitoring changes in it, and never calibrates, because of [#7](https://github.com/paulhampson/smart-coaster-fw/issues/7). Remove these limits when the bug is fixed. Until DR-0022 it also turned the encoder at only 10 steps per second, because of [#11](https://github.com/paulhampson/smart-coaster-fw/issues/11). | Closed | 2026-12-30 | 2026-12-30 | The bug is fixed ([DR-0028](decisions/DR-0028-pass-on-drink-updates-in-every-state.md)). SIM-SOAK now makes long visits to the settings, takes drinks there and calibrates. |
 | OI-0014 | SYS-01 and SYS-04 can only be shown on a coaster, and SYS-06 only by a release, so no test has checked them yet. `cargo xtask coverage` lists them. When `smartcoaster-on-target` exists, make the check also need a test for each on-target ID in section 9 of the verification plan. | Open | 2026-12-30 | | |
 | OI-0015 | Starting update mode by writing the "update requested" value to the bootloader's state sector over SWD has not been tried (verification plan, section 6.2). Try it, or remove it from the plan, when RT-03 to RT-06 are written. | Closed | 2026-12-30 | 2026-12-31 | Tried on a coaster. After `0xE0` is written to the state sector over SWD and the coaster is reset, the bootloader starts in update mode without the button. It goes on doing so after each reset until an image is accepted or rejected ([DR-0042](decisions/DR-0042-refuse-large-images-and-restart-updates.md)). |
@@ -29,3 +29,4 @@ IDs always increase and are never reused. Closed items stay in the table.
 | OI-0020 | A saved daily target time of 00:00 has always passed, so the whole target is due all day. Should 00:00 mean the end of the day instead? See [DR-0039](decisions/DR-0039-default-daily-target-time.md). | Open | 2026-12-31 | | |
 | OI-0021 | The clock and the log hold local time. After a change for daylight saving time, the last-hour figure is wrong for up to an hour, and a change across midnight starts a new total. When time zones are added (TIM-03, TIM-04), should the log be recorded in UTC? Records from before hold local time and need a plan. See [DR-0046](decisions/DR-0046-restore-the-whole-days-total.md), Amendment 2. | Open | 2026-12-31 | | |
 | OI-0022 | If the clock is corrected back across midnight by a few seconds, the new day starts twice, and a drink in between disappears from the total until a restart. When a computer can send the time, how should this be avoided? One way is not to correct the clock close to midnight. See [DR-0046](decisions/DR-0046-restore-the-whole-days-total.md), Amendment 2. | Open | 2026-12-31 | | |
+| OI-0023 | On a coaster, `log fill 20` sent again and again for about 105 s ended with the USB connection closed, and made display writes fail many times. The command writes flash in the high-priority tasks, so it holds up the others. HT-12 needs to fill the whole log. Find out why the connection closed, and whether the storage task should do the writing. | Open | 2027-01-01 | | |
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
index c352a4a..a35bcab 100644
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -3,7 +3,7 @@
 How the firmware, host tools and web page are verified against [REQUIREMENTS.md](REQUIREMENTS.md).
 
 - **Status:** partly built. The off-device layers run in CI. The test image and the on-target test program are built too,
-  with the first on-target test, HT-01. The other on-target tests, the report and the release gate are not built yet.
+  with the on-target tests HT-01 to HT-04. The other on-target tests, the report and the release gate are not built yet.
 - **Off device:** four layers of automated tests that run in CI on every pull request.
 - **On target:** automated tests on a real coaster, connected by SWD and USB. A person starts them, and they produce a
   test report. A firmware release is published only if a CI check accepts that report.
@@ -201,7 +201,7 @@ extra command, `sim advance <seconds>`, moves its clock.
 | SIM-ERR | Scale and clock faults while monitoring, in settings and while calibrating; input must keep working. After a failed calibration it stops until a restart, until WGH-06 is built. The faults are read from the error log after a restart, then cleared through the menu |
 | SIM-SOAK | At least 30 simulated days of random but repeatable input, with long visits to the settings, shared between four coasters that run side by side; no panic, no stall, no heap growth |
 | SIM-CLI | Every command in section 4.2; damaged, repeated and wrong requests |
-| SIM-OT | The on-target test program (section 6.1) with a simulated coaster: HT-01 passes, and an error message or a panic fails a test |
+| SIM-OT | The on-target test program (section 6.1) with a simulated coaster: every on-target test passes, and an error message or a panic fails a test |
 
 **Firmware update and tools.** `smartcoaster-bootloader-sim` is a coaster in update mode: the real download loop, updater
 and start-up swap, with its flash in memory. After each transfer, the tests check which firmware it would start.
@@ -284,6 +284,7 @@ a CRC-16 of the line, up to the space before the `*`. It is CRC-16/IBM-3740, in
 | `btn press\|release\|click\|hold <ms>` | Drive the button input. A click lasts 50 ms |
 | `enc <n> [speed]` | Turn the encoder `n` steps; negative is anticlockwise. The speed is 1 to 50 steps per second, or 10 if left out |
 | `weight real\|set <grams>\|raw <counts>\|noise <counts>` | Use the real scale, or replace its raw readings |
+| `weight readings <n>` | The last readings that the scale's driver gave, at most 32, with a number above `n`. For each: its number, the time since start-up, the raw reading or `error`, and how long the clock line was high at most. A replaced weight does not change them |
 | `fault scale\|rtc on\|off` | Make the scale or clock driver return errors |
 | `rtc get\|set <ISO date-time>` | Read or set the clock chip |
 | `setting get\|set <name> [value]` | Read or write a stored setting: `led-brightness`, `display-brightness`, `display-timeout`, `layout`, `empty-limit`, `target-type`, `target-daily`, `target-hourly`, `target-time`, `tare`, `gradient` or `noise-bits` |
@@ -421,8 +422,10 @@ flowchart LR
   `Coaster` object with methods such as `click()`, `turn(n)`, `set_weight(g)`, `wait_for_screen(image)` and
   `power_cycle()`.
 - **Clean-up is automatic.** Before each test the program restores a known state: default settings, no faults, inputs let
-  go, the real scale. It resets the coaster with the probe, which does all of this except the settings. Restoring those is
-  added with the first test that changes them. A panic in a test is caught, recorded as a failure, and the run continues.
+  go, the real scale. It resets the coaster with the probe, which does all of this except the settings. For those, it
+  erases the settings area (8 KB at `0x10FFE000`) while the processor is halted. The history stays, so a test compares
+  totals with the one at its start. A panic in a test is caught, recorded as a failure, and the run continues.
+- **Measured values:** a test can add lines with what it measured to the output and to the JUnit file.
 - **No old screens.** Before each reset the program overwrites `DISPLAY_MIRROR` and the marks of both logs in RAM. RAM
   keeps its contents through a reset, so a test could otherwise accept a screen from before it.
 - **Shared code.** Message, log and settings types, reference images and image comparison come from the same crates as the
@@ -481,9 +484,9 @@ fails the test, even if its own checks pass.
 | ID | Test | Pass when |
 |---|---|---|
 | HT-01 | Start-up | The monitoring wait screen appears within 5 s, with the display on; no errors in the log |
-| HT-02 | Real scale | Readings arrive at least 4 times per second; noise with no load is within the agreed limit; driver errors are zero over 60 s |
+| HT-02 | Real scale | For 60 s at rest, then 60 s in which settings are saved all the time: readings arrive at least 4 times per second; with no load they stay within 2.5 g of the middle one, except for at most 1% false readings, more than 10 g away; no driver errors; the scale's clock line is never high for more than 60 µs |
 | HT-03 | Calibration | Following the screens with injected loads gives a 500 g reading within 1 g, and it survives a reset |
-| HT-04 | Drink cycle | Place 400 g, lift, replace at 250 g: total rises by 150 ml. Refill leaves it unchanged. A 9 g change is ignored |
+| HT-04 | Drink cycle | Place 400 g, lift, replace at 250 g: total rises by 150 ml. Refill leaves it unchanged. A 9 g change while the vessel stands on the coaster is ignored |
 | HT-05 | Rates and targets | Day average, last-hour figure and both target types match values calculated by the test |
 | HT-06 | Midnight | Clock set to 23:59:50; the total resets and the screen shows it within 60 s |
 | HT-07 | Monitoring layouts | Each of the five layouts matches its reference image; the choice survives a reset |
````
