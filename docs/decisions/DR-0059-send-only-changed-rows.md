# DR-0059: Send only the changed rows of the screen

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | DSP-19, new. DSP-18 |
| **Related** | Issue [#83](https://github.com/paulhampson/smart-coaster-fw/issues/83). Builds on [DR-0053](DR-0053-faster-screen-redraw.md), which stays in force. [DR-0010](DR-0010-display-recorder-and-golden-images.md). Architecture, sections 3 and 4. Verification plan, sections 3.3, 5 and 9 |

## Context

Each redraw sends the whole screen, even if nothing on it has changed. At 400 kHz that takes 30 ms (DR-0053), and the
storage, monitoring and application tasks wait meanwhile. It happens at least 5 times a second. Most redraws change little
or nothing.

- **The display allows partial writes.** The SH1106 divides the screen into 8 rows, each 8 pixels high. Each row can be
  written on its own (datasheet version 2.2). The display keeps what it was sent.
- **The driver library does not offer them.** `sh1106` 0.5.0 always sends all 8 rows.
- **We already have what is needed.** The recorder (DR-0010) sees each row on its way to the display, and keeps a copy of
  the last picture that the display accepted.

Sending everything has one benefit today. A picture that was disturbed, for example by interference, is repaired by the next
redraw. That must not be lost.

## Decision

The application leaves out rows that have not changed since the display accepted them. A new, small part named
`ChangedRows` does this. It sits between the recorder and the I2C interface.

```mermaid
flowchart LR
    screens["Screens"] --> gm["sh1106<br/>GraphicsMode"] --> rec["Recorder"] --> rows["ChangedRows,<br/>new"] --> i2c["I2C"] --> panel["Display"]
    rec --> mir["DISPLAY_MIRROR"]
    mir -. "last accepted picture" .-> rows
```

For each row of a redraw, it sends the row if one of these is true, and otherwise leaves it out:

1. The row differs from the copy.
2. It is not known what the display holds: after a start, and after a failed write of that row.
3. It is this row's turn to be repaired. Each redraw sends one more row in this way, one after the other. After 8 redraws,
   all rows have been sent again.

While the screen is on there are at least 5 redraws a second, so a disturbed picture is repaired within about 1.6 s.

- The recorder does not change. The copy still holds the whole picture, so tests read the screen as before.
- The short commands before each row are still sent. They take about 0.25 ms a row.
- The bootloader does not change. It has no recorder, little free flash, and draws only when something changes.

## User interface

None. Every screen stays the same. The one difference is that a disturbed picture is repaired within about 1.6 s, not 0.2 s.

## What it saves

Calculated from the reference images of the real screens and the measured 30 ms for a whole screen. The results on a coaster
are [below](#measured-on-a-coaster). The repair row is included. It costs nothing if that row has changed anyway.

| Change on the screen | Rows changed | Time to send | Now |
|---|---|---|---|
| Nothing | 0 | 5 ms | 30 ms |
| Editing a digit | 2 | 9 to 12 ms | 30 ms |
| One step in the main or drink menu | 3 to 4 | 12 to 19 ms | 30 ms |
| One step in the device menu | 3 to 7 | 12 to 30 ms | 30 ms |
| Another monitoring layout | 3 to 7 | 12 to 30 ms | 30 ms |

Drawing the picture in memory takes about 15 ms more in each case, and does not change. So the bus carries much less, but
the time from an input to the screen shrinks by less than these numbers suggest.

**Flicker.** Sending the same picture again should not flicker, because the display never goes blank in between. What can be
seen is a change that runs down the screen. This change shortens that a little. Whether any flicker is left needs a person
to look at the panel.

### Measured on a coaster

Added on 2027-01-01, after approval. The decision is unchanged. Measured on the test coaster on 2026-12-31, with the code of
this change at commit `1a21ea6`. A debug probe read the recorder's frame counter about 3,000 times a second.

| Change on the screen | Redraws | Time to send | Calculated | Whole screen each time, at 400 kHz | At 100 kHz |
|---|---|---|---|---|---|
| Nothing, monitoring screen, release build | 116 | 5.7 ms (median) | 5 ms | 29 ms | 112 ms |
| Nothing, main menu, test image | 60 | 5.6 ms (median) | 5 ms | 29 ms | 112 ms |
| One step in the main menu, test image | 55 | 15 to 20 ms | 12 to 19 ms | 29 ms | 112 ms |

- **Accuracy:** some reads by the probe were slow. The range for a menu step comes from the 12 redraws whose start and end
  are known to within 1.2 ms. They took 15.3 to 19.6 ms. The others gave up to 22 ms, with a larger error.
- **The 29 ms:** 122 redraws of the build at `cb049dd`, which had only the changes of DR-0053, in both programs. They took
  27.8 to 29.4 ms. Nothing was wrong in its log in 60 s. The bootloader's own screen and log were not checked.
- **From the encoder command to the end of the redraw:** median 36.5 ms, over 55 steps. One value of 515 ms was a gap of
  295 ms in the reading, in which the coaster went on drawing.
- **Display errors in the log:** none in 30 s on the monitoring screen and 40 s in the menu.
- **The panel:** Paul Hampson tried a later build, `d075a70`, on a coaster. The screen works, with no issues.
- **Not run on a coaster:** the code after the last rebase onto `main`, and the later fix that draws a new screen once, not
  twice. `ChangedRows` is the same in them.

## Why this option

- It saves most of the traffic with little code, because the copy of the picture already exists.
- It needs no new dependency and no change to the driver library, and only a few bytes of memory.
- It can be tested fully on a computer.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | A disturbed picture is repaired in 0.2 s | The bus and the other tasks are held up for nothing most of the time |
| Leave out only whole redraws that change nothing | Even simpler | No gain while the user turns the encoder |
| Send only the changed part of each row | Saves more when few pixels change, such as one digit | The driver's I2C code accepts only whole rows. We would have to write our own |
| No repair row | An unchanged screen takes 2 ms | A disturbed picture would stay until that row changes |
| Send the whole screen once a second as well | Repairs within 1 s | One slow redraw a second, which could delay an input |
| Do it inside the recorder | One part fewer | The recorder is there to pass everything on, and its tests check that |
| Another display library | Might have this built in | A new dependency, and all display code would have to change |

## Consequences

- Other low-priority tasks wait for a shorter time in most redraws.
- The time that a redraw takes now depends on what changed.
- Stored data, the update protocol and dependencies do not change.

## Benefits

- Much less bus traffic, mostly when the coaster just stands there.
- Inputs that change little are shown a little sooner.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A row is left out by mistake, and the screen shows old content | Unlikely, minor | Tests compare what a simulated display holds with what was drawn. The repair row corrects it within about 1.6 s |
| The display loses its settings, not only its picture | Very unlikely | As today: only a restart sets the display up again |
| Repairing takes longer than today | Certain, minor | The new requirement DSP-19 sets the limit |

## Verification

Written first, and seen to fail. A simulated display keeps its own memory, so that the tests see what a person would see.

| Test | Requirement |
|---|---|
| **CT-DSP:** the first redraw sends all rows. A redraw without changes sends one row | DSP-18 |
| **CT-DSP:** after changes to any set of rows, the simulated display shows exactly what was drawn | DSP-18 |
| **CT-DSP:** a disturbed row of the simulated display is right again after at most 8 redraws that change nothing | DSP-19 |
| **CT-DSP:** a row whose write failed is sent again in the next redraw | DSP-19 |

The existing tests of the recorder and of every screen stay as they are, and must still pass.

**On a coaster, through the bench:** the time to send when nothing changes and while the menu is used, with no display errors
in the log. The bench has no camera, so a person has to look at the panel.

## Changes to grounding documents

The UI specification does not change. Applied after approval.

````diff
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
+| DSP-19 | While the screen is on, a disturbed picture shall be corrected within 2 s, unless a history read or flash write is in progress. | Implemented | `CORE/hmi/changed_rows.rs` |
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ section 3, `hmi`
-... `Recorder` keeps a copy of what the display was sent, for tests. |
+... `Recorder` keeps a copy of the picture on the display, for tests. `ChangedRows` uses it to leave out rows that have not changed. |
@@ section 4, "Things to know"
-- **The display blocks its level.** The SH1106 driver uses blocking I2C and sends the whole 1024-byte frame each
-  time. The bus runs at 400 kHz, the most that the display is made for, so that takes about 30 ms (*measured*). The other
-  low-priority tasks wait during each frame. There are at least 33 ms between frames. A redraw that falls due sooner is
-  delayed until then, not dropped.
+- **The display blocks its level.** The SH1106 driver uses blocking I2C, and the other low-priority tasks wait during each
+  frame. The bus runs at 400 kHz, the most that the display is made for. A whole frame takes about 30 ms (*measured*).
+  There are at least 33 ms between frames. A redraw that falls due sooner is delayed until then, not dropped.
+- **Only changed rows are sent.** The application leaves out each of the 8 rows that has not changed. One more row is sent
+  with each redraw, in turn, so that a disturbed picture is repaired after 8 redraws. The bootloader sends whole frames.
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ section 3.3
-| CT-DSP | Display manager | An input just after a redraw is shown once 33 ms have passed; several share one redraw |
+| CT-DSP | Display manager and changed rows | An input just after a redraw is shown once 33 ms have passed; several share one redraw; only changed rows and one more are sent; a disturbed row and a failed write are repaired |
@@ section 5
-A **recorder** sits between the `sh1106` driver and its I2C interface. It forwards everything and keeps a copy of what the
-display accepted.
+A **recorder** sits between the `sh1106` driver and its I2C interface. It forwards everything and keeps a copy of what the
+display accepted. Behind it, `ChangedRows` leaves out rows that the display already holds. The copy is still the whole
+picture.
-    rec --> i2c["I2C"] --> panel["Display"]
+    rec --> rows["ChangedRows"] --> i2c["I2C"] --> panel["Display"]
@@ section 9, Display
+| DSP-19 | CT-DSP | - |
````
