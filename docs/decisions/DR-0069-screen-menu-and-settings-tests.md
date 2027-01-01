# DR-0069: Test the screens, menu, settings and clock on a real coaster

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2027-01-01 |
| **Approved by** | Paul Hampson, 2027-01-01 |
| **Requirements** | DSP-01 to DSP-09, SET-02 to SET-09, SET-12, SET-15, TGT-02, TGT-03, TIM-01, TIM-02, NVM-01, SYS-01 to SYS-03. No status changes |
| **Related** | Extends [DR-0054](DR-0054-on-target-test-program.md) and [DR-0065](DR-0065-scale-calibration-and-drink-cycle-tests.md). Uses the images of [DR-0010](DR-0010-display-recorder-and-golden-images.md). No new open items |

## Context

The on-target test program has four tests. The verification plan describes five more that need only the screens, the
encoder and the button: monitoring layouts (HT-07), menu (HT-09), settings (HT-10), date and time (HT-11), and the test
mode, About and heap screens (HT-17).

They must use the same reference images as CI. Two things make that hard:

- **The images show fixed figures,** such as an average of 142 ml/hour and a clock at 14:25 on 14 March 2026. A real
  coaster shows its own.
- **Some screens can never match an image:** About shows the version and commit of the build, and the heap screen shows
  the memory in use.

### What a trial on the simulated coaster showed

A throwaway script ran on 2027-01-01. **Nothing of this has run on a real coaster yet.**

| Question | Result |
|---|---|
| Can test commands bring the coaster to the figures in the images? | Yes. With a chosen clock, targets and drinks, all five layouts matched in every pixel below the status bar: with a vessel, without one, and in hourly mode |
| Can the clock in the status bar match too? | Yes, with no drinks and no target. All five layouts then matched in every pixel of the screen |
| Does the heap screen agree with `mem`? | Yes, 5,424 bytes on both |

## Decision

Add the five tests to the on-target tests. They use the existing reference images and test commands. **The firmware and
the images do not change.**

```mermaid
flowchart LR
    png["Reference images<br/>in smartcoaster-core"] --> ci["Screen tests in CI"]
    png --> ot["On-target tests"]
    ot --> sim["Simulated coaster, in CI"]
    ot --> real["Real coaster"]
```

| Test | What it does |
|---|---|
| **HT-07** Monitoring layouts | Sets up the figures in the images with injected drinks. Turns through the five layouts four times: with no figures, where the date and time must match too, then with typical figures, without a vessel, and in hourly mode. Then it chooses layout 3, restarts, and checks that layout 3 comes back |
| **HT-09** Menu | Opens the menu, and turns forwards and backwards through every item of all three pages. Each must match its image. Leaves through Back and Exit |
| **HT-10** Settings | See below |
| **HT-11** Date and time | Goes through every field with its images, and cancels: the clock goes on. Then changes all five fields and saves: the clock chip has the new time. After a restart it has moved on by the time that has passed, to within 2 s |
| **HT-17** Test mode, About and heap | Turns, presses and weighs in test mode, and compares the screen with its image and with `status`. A hold of 1.5 s stays there, and one of 2.1 s leaves. The text on the About and heap screens must be what `version` and `mem` say |

**HT-10 in detail.** For each number and time, it goes through every field with its images and cancels, then enters a new
value and saves. Each option of a list is compared with its image.

| Setting | How the test sees that it takes effect |
|---|---|
| Target type, daily and hourly target, target time | The mode, target and target rate in `status` |
| LED brightness | The colours sent to the LEDs are dark for Off, and brighter with each step |
| Display brightness | The contrast that the display was sent |
| Display timeout | With 5 minutes chosen, the display goes off 5 minutes ± 5 s after the last input |
| Empty limit | After a scale error, 25 g that are left count as a lifted vessel, not as a drink. This needs an injected fault, so the message `Scale reading failed` is expected in this test |

After a restart, it checks the stored values and the effects again. The layout is in HT-07, and calibration in HT-03.

**Reading text.** For the values that no image can hold, the program reads the rows of text from the screen. It compares
each character cell with the 6 x 10 font that the firmware draws with. A cell that is no character fails the test.

**The clock.** Four of the tests set it. Each puts it back at its end, from the time at its start and the time that has
passed.

## User interface

Coaster users will see no difference. Developers see five more tests. **The figures below are examples, not results.**

`cargo xtask on-target --list` now gives HT-01 to HT-04. After:

```text
HT-01 Start-up (SYS-01)
HT-02 Real scale (WGH-01, SYS-01)
HT-03 Calibration (WGH-02, WGH-03, WGH-04)
HT-04 Drink cycle (MON-01, MON-02, MON-03, MON-04, SYS-09)
HT-07 Monitoring layouts (DSP-01, DSP-02, DSP-03, DSP-04, DSP-05, DSP-06, DSP-07, DSP-08, DSP-09)
HT-09 Menu (SET-02, SET-03, SET-04, SET-05)
HT-10 Settings (TGT-02, TGT-03, SET-06, SET-07, SET-08, SET-09, SET-15, NVM-01)
HT-11 Date and time (SET-09, TIM-01, TIM-02, SYS-01)
HT-17 Test mode, About and heap screens (SET-12, SYS-02, SYS-03)
```

A run adds these lines after HT-04:

```text
HT-07 Monitoring layouts: passed in 70.2 s
  21 screens match their images
HT-09 Menu: passed in 20.4 s
  40 screens match their images
HT-10 Settings: passed in 400.8 s
  70 screens match their images
  the display went off 300.2 s after the last input
HT-11 Date and time: passed in 40.1 s
  13 screens match their images
  after a restart, the clock is 0.6 s from the time that it should have
HT-17 Test mode, About and heap screens: passed in 35.7 s
  heap in use: 1532 bytes on the screen, 1532 by command
```

A failure is shown as before, for example `no layout-3-typical screen within 62 s. The closest screen had 83 other pixels`.

## Why this option

- CI and the coaster use the same image files, so they cannot drift apart.
- Whole screens are compared, not only parts of them.
- Text that differs between builds is compared with what the firmware reports, so it is still checked.
- The same tests run on the simulated coaster in CI, so they are kept working without a coaster.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | Screens, settings and clock stay untested on a coaster |
| New images with figures that are easy to reach | Simpler set-up | A second set of images to keep. They would not be the ones that CI checks for each layout |
| Draw the expected screen in the test program, from `status` | Works with any figures | The code under test would also make the expected result. It would not use the images |
| Compare only the parts that do not change | Simple | Wrong figures would not be noticed |
| Add a command that gives the text on the screen | No text reader | It would not check what the display was sent |
| Leave the 5-minute wait to HT-14 | A run is 5 minutes shorter | HT-14 is not built, so the timeout would not be seen to take effect |
| Leave the clock as the tests set it | Less code | Later tests and the bench coaster would have a wrong date |

## Consequences

- A full on-target run takes about 14 minutes in place of 4. The plan's target is 90 minutes for all tests.
- The CI job for the simulated coaster takes longer. The time will be measured and reported.
- The test program uses `embedded-graphics` directly, for its font. The workspace has it already, in the same version, so
  it is not a new dependency.
- The release and test images, stored data and the update protocol do not change.
- An intended change to a screen changes its image once, for CI and the coaster.

## Benefits

- The screens, menu, settings and clock are proven on the real processor, flash, clock chip and display link.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The figures in the images are right only for a minute by the coaster's clock | Certain, minor | The test sets the clock again before each round of layouts |
| The firmware rounds a figure differently later, and HT-07 fails | Possible, minor | It fails in CI first, with a picture of the difference |
| `Scale reading failed` is expected in HT-10, so a real scale fault in that test is not reported | Unlikely, minor | HT-02 checks the real scale |
| The coaster stops in a test that has set the clock, and keeps a wrong date | Possible, minor | The report shows the failure. The date can be set in the menu |
| The program reads a character wrongly | Unlikely, minor | It accepts only exact matches. Tests read existing images with known text |

## Verification

Tests come first, and are seen to fail:

| Test | What it shows |
|---|---|
| Tests of the text reader, on the About and heap images | The text is read, and a damaged character or an inverted row is refused |
| Tests of comparing only some rows, on a pretend coaster | A wrong pixel fails in a compared row, and not in one that is left out |
| Tests of putting the clock back, on a pretend coaster | The time that has passed is added, also after a failure |
| SIM-OT | The five tests pass on the simulated coaster |
| Faults put in on purpose, in throwaway builds | Each of the five tests fails for a fault of its own, such as a setting that is not saved |

On the test coaster, with the final build: all nine tests, and the five new ones more than once.

Also: all other tests, format, lint, all firmware builds, size and coverage checks.

**Will not be tested:** that the panel lights up, because the tests see only what it was sent. Real loss of power, for
which a reset by the debug probe stands in. The clock's battery. Other coasters.

## Changes to grounding documents

Applied after approval. REQUIREMENTS.md, ARCHITECTURE.md and UI_SPECIFICATION.md do not change.

````diff
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
index a4eca1c..6ae8ab3 100644
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -3,7 +3,8 @@
 How the firmware, host tools and web page are verified against [REQUIREMENTS.md](REQUIREMENTS.md).
 
 - **Status:** partly built. The off-device layers run in CI. The test image and the on-target test program are built too,
-  with the on-target tests HT-01 to HT-04. The other on-target tests, the report and the release gate are not built yet.
+  with the on-target tests HT-01 to HT-04, HT-07, HT-09 to HT-11 and HT-17. The other on-target tests, the report and
+  the release gate are not built yet.
 - **Off device:** four layers of automated tests that run in CI on every pull request.
 - **On target:** automated tests on a real coaster, connected by SWD and USB. A person starts them, and they produce a
   test report. A firmware release is published only if a CI check accepts that report.
@@ -424,12 +425,18 @@ flowchart LR
 - **Clean-up is automatic.** Before each test the program restores a known state: default settings, no faults, inputs let
   go, the real scale. It resets the coaster with the probe, which does all of this except the settings. For those, it
   erases the settings area (8 KB at `0x10FFE000`) while the processor is halted. The history stays, so a test compares
-  totals with the one at its start. A panic in a test is caught, recorded as a failure, and the run continues.
+  totals with the one at its start. A test that sets the clock puts it back to the right time at its end, unless the
+  coaster has stopped or the time limit has passed. A panic in a test is caught, recorded as a failure, and the run
+  continues.
 - **Measured values:** a test can add lines with what it measured to the output and to the JUnit file.
 - **No old screens.** Before each reset the program overwrites `DISPLAY_MIRROR` and the marks of both logs in RAM. RAM
   keeps its contents through a reset, so a test could otherwise accept a screen from before it.
 - **Shared code.** Message, log and settings types, reference images and image comparison come from the same crates as the
-  off-device tests, so there is no second copy to maintain.
+  off-device tests, so there is no second copy to maintain. A test sets up the clock, the targets and the drinks that an
+  image needs, so that the whole screen matches, except for a clock that goes on by itself.
+- **Reading text:** the values on the About and heap screens, and the clock in test mode, differ with the build or from
+  second to second. No image can hold them, so the program reads the text in those rows, with the font that the screens
+  use, and compares it with the replies to commands.
 - **Two connections behind one trait.** `Coaster` works over USB serial to a real coaster, or over a pseudo-terminal to the
   simulated one. The SIM tests in section 3.5 use it in CI.
 - **Output:** the JSON report and JUnit file (section 8.2), and the evidence zip. So far, there is a folder with the
@@ -489,17 +496,17 @@ fails the test, even if its own checks pass.
 | HT-04 | Drink cycle | Place 400 g, lift, replace at 250 g: total rises by 150 ml. Refill leaves it unchanged. A 9 g change while the vessel stands on the coaster is ignored |
 | HT-05 | Rates and targets | Day average, last-hour figure and both target types match values calculated by the test |
 | HT-06 | Midnight | Clock set to 23:59:50; the total resets and the screen shows it within 60 s |
-| HT-07 | Monitoring layouts | Each of the five layouts matches its reference image; the choice survives a reset |
+| HT-07 | Monitoring layouts | Each of the five layouts matches its reference image, with and without a vessel and in both target modes, and once with the date and time; the choice survives a reset |
 | HT-08 | Input | 200 encoder steps in each direction and 100 presses, at normal and fast speeds: none lost at normal speed, no panic at any speed, and each step at normal speed is on the screen within 200 ms |
-| HT-09 | Menu | Every item is reached with the encoder and matches its reference image |
-| HT-10 | Settings | Every setting is changed through the screens, takes effect, and survives a reset |
-| HT-11 | Date and time | Setting them through the screens changes the clock chip; time keeps running across a reset |
+| HT-09 | Menu | A press opens the menu at its first item. Every item is reached with the encoder, in both directions, and matches its reference image. Back and Exit work |
+| HT-10 | Settings | Every setting is changed through the screens, takes effect, and survives a reset. Cancel changes nothing. Each option and each field matches its reference image. With a timeout of 5 minutes, the display goes off after 5 minutes ± 5 s. The monitoring layout is in HT-07, and calibration in HT-03 |
+| HT-11 | Date and time | Setting them through the screens changes the clock chip, and Cancel does not; each field matches its reference image; time keeps running across a reset, to within 2 s |
 | HT-12 | History | Fill the log past its limit; the oldest records go, the rest read back; clearing asks first and defaults to "No" |
 | HT-13 | Monitoring during settings | 10 minutes in the menu with drinks injected; totals are right and input still works |
 | HT-14 | Display timeout | With a 5-minute timeout the monitoring screen blanks at 5 minutes ± 5 s, and wakes on input, which does nothing else, and when a vessel is lifted |
 | HT-15 | LEDs | The colours sent match the state and thresholds, to within one step; 240 ± 24 updates per second, including during a 60-second log read |
 | HT-16 | Scale fault | The error screen and LED pattern appear, and input still works |
-| HT-17 | Test mode, About and heap screens | Values match `status`, `version` and `mem`; a 2 s hold leaves test mode |
+| HT-17 | Test mode, About and heap screens | Values match `status`, `rtc get`, `version` and `mem`; a 2 s hold leaves test mode, and a 1.5 s hold does not |
 | HT-18 | Load | 15 minutes of combined drinks, menu use and log writes: every task keeps running, input reaches the screen within 500 ms, heap returns to its starting level, and stack has at least 25% spare |
 
 ### 7.2 Release image and bootloader
````
