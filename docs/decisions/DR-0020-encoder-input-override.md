# DR-0020: Turn the encoder by overriding the chip's input, not by pulling its lines low

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Requirements** | None. SYS-10 stays Planned. No status changes |
| **Related** | Closes OI-0002 and OI-0010. New open item OI-0015. Found [#67](https://github.com/paulhampson/smart-coaster-fw/issues/67). Verification plan, sections 4.2, 5, 6.1 and 6.2 |

## Context

The on-target tests need two things that had never been tried on a coaster: operating the button and encoder through the
RP2040's pin registers (OI-0002), and reading `DISPLAY_MIRROR` with a debug probe (OI-0010). Both were tried, over SWD,
on a coaster with PCB revision 1.

**What was run.** A release build of the application from commit `9a229de`, started by the released v2026.1.0 bootloader.
A small trial program used the `probe-rs` 0.32.0 library with a Raspberry Pi Debug Probe. The program is not kept: the
test program of section 6.1 will replace it.

| Question | Result |
|---|---|
| Do the button's values work? | Yes. 20 presses of 50 ms gave a press count of 20 |
| Do the encoder's values work? | **No.** Both lines were low at rest. "Pull low" changed nothing, and "let go" never gave a high line, in 20 tries on each |
| Does overriding the chip's input work for the encoder? | Yes. 50 steps clockwise and 50 anticlockwise at 10 per second, and 50 clockwise at 50 per second, gave counts of exactly 100 and 50 |
| Can the probe find `DISPLAY_MIRROR` by name? | Yes, at `0x200042FC` in this build |
| Are the frames whole? | Yes. In 12 s of reading without a pause, all 60 frames that were drawn were read. Frames that were read more than once were the same each time. 10 menu screens in each run matched their reference images in every pixel |
| Are partial frames refused? | Yes. In 12 s, 60 reads were refused because the counter changed during them, and none that was accepted held a mix of frames |
| Does reading slow the firmware? | No. The coaster's clock and the computer's agreed within 0.1 ms over 12 s, and it drew 5 frames a second with and without reading |
| How long does a read take? | 19 ms, at a probe speed of 4 MHz and of 10 MHz |

The run was made three times. The step and press counts were read from the screen in two of them. Three more things were
found:

- **Connecting stops the firmware.** Each new `probe-rs` connection costs it 50 to 59 ms at 4 MHz, and 32 to 34 ms at
  10 MHz.
- **`probe-rs` holds back writes** until the next read. In the first attempt, a press of 50 ms was not seen at all.
- **Holding the button at start-up works**, with a data watchpoint. But the v2026.1.0 bootloader needed 4.56 s to enter
  update mode, in three tries, not the 2 s in BOOT-01. The button check redraws the screen each time that it reads the
  button, which probably takes the extra time. The current bootloader has the same steps and has not been measured. This
  is [#67](https://github.com/paulhampson/smart-coaster-fw/issues/67).

**Why the encoder's values cannot work.** Each step changes both lines, from high to low or from low to high. The knob can
therefore rest with both contacts closed.

## Decision

Turn the encoder by overriding the level that the RP2040 reads from its pins, and the level that its interrupts see. Keep
pulling the line low for the button. Correct the verification plan, and add what was measured.

```mermaid
flowchart LR
    contact["Encoder contact<br/>may be closed at rest"] --> pin["Pin"]
    pin --> over{"Input and interrupt<br/>override"}
    probe["Debug probe, or<br/>enc command"] -- "low, high<br/>or let go" --> over
    over --> int["Interrupt"] --> fw["Debouncer and<br/>decoder"]
    over --> level["Pin level"] --> fw
```

Both overrides are in the same register as the plan's old values, so one write changes a line. The steps, and the values,
are in the changes below. The `enc` command of the test image will work in the same way.

No firmware, test or tool changes. This change is only to documents.

## User interface

None. Users will see no difference.

## Why this option

- It works in whichever position the knob rests.
- It never drives a pin against a closed contact.
- Interrupts, debouncer and decoder still do their real work. Only the pin itself is left out.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | The encoder cannot be turned when it rests with its contacts closed, so most on-target tests could not run |
| Ask for the knob to be left with both lines high | The pin voltage really changes | Tests would depend on how someone left the knob. Nobody is there to turn it in an unattended run |
| Drive the lines high as well as low | The pin voltage really changes | It shorts the RP2040's output to ground through the closed contact |
| Add relays or a motor to the rig | Tests the contacts too | Extra hardware and wiring. The plan needs no wiring today |
| Override the button's input too | One method for all three | Pulling the line low works, and also tests the pin and its pull-up |
| Keep the trial program in the repository | Anyone can repeat the trial | It would add `probe-rs` before its dependency review, for code that the test program will replace |

## Consequences

- The on-target tests can turn the encoder on both images.
- The physical knob has no effect while a test holds the override.
- The plan says how to press the button at start-up without an address from the bootloader's ELF file.
- Coasters, stored data, the update protocol and the host tools do not change.

## Benefits

- Two assumptions that the on-target tests depend on are settled.
- The person who writes the test program does not have to find out about held-back writes and connection pauses again.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The encoder's own wiring is no longer tested by injected steps | Certain, minor | Section 10 already leaves the feel of the encoder to a manual check |
| A test lets go after an odd number of steps, which adds a step | Possible, minor | The plan gives the rule. The test program can keep it in one place |
| A knob that rests with both lines high behaves differently | Unlikely, minor | It was not seen, because the knob on this coaster rested low. The test reads the real levels first. The button, whose line rests high, was also worked by overriding its input |
| RT-03 fails because of the long hold that the bootloader needs | Likely, moderate | That is what the test is for. The bug is [#67](https://github.com/paulhampson/smart-coaster-fw/issues/67) |

## Verification

The change is to documents only, so there is no new automated test, and no requirement gets one. The results above are the
evidence. The links, tables and diagram are checked, and `cargo xtask coverage` is run, because it reads the plan.

**Not tested:** a knob resting with both lines high; more than 50 steps per second; the current bootloader; update mode by
writing the state sector (OI-0015); the test image, whose USB interface is not built yet; the `defmt` log during the
trial. Whether the panel shows what the mirror holds was not looked at.

## Changes to grounding documents

Applied after approval. REQUIREMENTS.md and ARCHITECTURE.md do not change.

````diff
diff --git a/docs/OPEN_ITEMS.md b/docs/OPEN_ITEMS.md
index 6ddb5a6..d57c447 100644
--- a/docs/OPEN_ITEMS.md
+++ b/docs/OPEN_ITEMS.md
@@ -9,5 +9,5 @@ IDs always increase and are never reused. Closed items stay in the table.
 |---|---|---|---|---|---|
 | OI-0001 | Once the daily target time has passed, all of the remaining target is treated as due now, until midnight. Is that intended? See [#17](https://github.com/paulhampson/smart-coaster-fw/issues/17). | Open | 2026-12-28 | | |
-| OI-0002 | Operating the button and encoder through the RP2040 pad registers has not been tried on a coaster. The on-target tests depend on it (verification plan, sections 4.2 and 6.2). | Open | 2026-12-28 | | |
+| OI-0002 | Operating the button and encoder through the RP2040 pad registers has not been tried on a coaster. The on-target tests depend on it (verification plan, sections 4.2 and 6.2). | Closed | 2026-12-28 | 2026-12-30 | Tried on a coaster. The button works as planned. The encoder can rest with both contacts closed, so its lines cannot be pulled low. Overriding the chip's input works, and the plan now says so ([DR-0020](decisions/DR-0020-encoder-input-override.md)). |
 | OI-0003 | Choose a USB hub that can switch off power for the test rig, and check that it really cuts power (verification plan, section 6). | Open | 2026-12-28 | | |
 | OI-0004 | The USB command interface has not been tried on a coaster. Check that it answers within 1 second during flash erases and heavy load, and that it reconnects after a reset (verification plan, section 4). | Open | 2026-12-29 | | |
@@ -17,7 +17,8 @@ IDs always increase and are never reused. Closed items stay in the table.
 | OI-0008 | `SetNumberScreen` relies on subtraction wrapping round when a digit is turned below zero. The released firmware is built that way and shows 0. A computer test build panics instead, so no test covers it. Use an explicit wrapping or saturating subtraction. | Open | 2026-12-30 | | |
 | OI-0009 | Turning the encoder back on the first monitoring layout, or on the first line of the About screen, relies on subtraction wrapping round, as in OI-0008. The released firmware is built that way and works. A computer test build panics instead, so no test covers it. Use an explicit wrapping subtraction. | Open | 2026-12-30 | | |
-| OI-0010 | `DISPLAY_MIRROR` has not been read from a coaster. Check that a debug probe finds it by name in the release image and reads complete frames while the firmware runs (verification plan, section 5). | Open | 2026-12-30 | | |
+| OI-0010 | `DISPLAY_MIRROR` has not been read from a coaster. Check that a debug probe finds it by name in the release image and reads complete frames while the firmware runs (verification plan, section 5). | Closed | 2026-12-30 | 2026-12-30 | Tried on a coaster with a release build. The probe finds it by name and reads whole frames while the firmware runs ([DR-0020](decisions/DR-0020-encoder-input-override.md)). |
 | OI-0011 | The bootloader with the download loop in `smartcoaster-bootloader-core` has not been run on a coaster. Install firmware over USB with it, and try a damaged image, before a bootloader is released (verification plan, RT-03 to RT-06). | Open | 2026-12-30 | | |
 | OI-0012 | A flash write or erase turns interrupts off. If that happens while a scale reading is being clocked out, the clock line could stay high for more than 60 µs, which resets the HX711 and gives one wrong reading. Check on a coaster whether this happens, and whether it is ever taken as a vessel being moved. | Open | 2026-12-30 | | |
 | OI-0013 | SIM-SOAK keeps each visit to the menu short, makes at most about two monitoring changes in it, and never calibrates, because of [#7](https://github.com/paulhampson/smart-coaster-fw/issues/7). It also turns the encoder at 10 steps per second, because of [#11](https://github.com/paulhampson/smart-coaster-fw/issues/11). Remove each limit when its bug is fixed. | Open | 2026-12-30 | | |
 | OI-0014 | SYS-01 and SYS-04 can only be shown on a coaster, and SYS-06 only by a release, so no test has checked them yet. `cargo xtask coverage` lists them. When `smartcoaster-on-target` exists, make the check also need a test for each on-target ID in section 9 of the verification plan. | Open | 2026-12-30 | | |
+| OI-0015 | Starting update mode by writing the "update requested" value to the bootloader's state sector over SWD has not been tried (verification plan, section 6.2). Try it, or remove it from the plan, when RT-03 to RT-06 are written. | Open | 2026-12-30 | | |
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
index a0091c8..fc84396 100644
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -277,8 +277,13 @@ a CRC-16 of the line, up to the space before the `*`. It is CRC-16/IBM-3740, in
 | `reset` | Restart the coaster |
 
-**How inputs are injected.** The three encoder lines have 5.1 kΩ pull-ups, and the switch connects them to ground. The
-command overrides the pad's output so that the RP2040 itself pulls the line low, then lets go. The pin voltage really
-changes, so interrupts, the debouncer and the encoder decoder are all tested. The line is only ever pulled low, so using
-the physical knob at the same time does no harm.
+**How inputs are injected.** The three encoder lines have 5.1 kΩ pull-ups, and the contacts connect them to ground.
+Interrupts, the debouncer and the encoder decoder are all tested. Using the physical knob at the same time does no harm.
+
+- **Button:** its line is high until it is pressed. The command overrides the pad's output so that the RP2040 itself
+  pulls the line low, then lets go. The pin voltage really changes.
+- **Encoder:** each step changes both lines, and the knob can rest with both contacts closed. Pulling a line low then
+  does nothing, and driving it high would short the RP2040's output to ground. The command therefore overrides the level
+  that the chip reads from the pin, and the one that its interrupt sees. The pin voltage does not change, and the
+  physical knob has no effect until the command lets go.
 
 **How weights are injected.** The replacement is at `AsyncStrainGaugeInterface`, the lowest software level above the
@@ -313,4 +318,8 @@ flowchart LR
 - **Trial:** a recorder of this design, run against the real `sh1106` 0.5.0 driver on a computer, matched the drawn image
   in all 8,192 pixels. The driver writes from column 2 of the controller's 132, so the recorder removes that offset.
+- **Trial on a coaster:** over SWD, a release build gave every frame that it drew, about 5 a second in test mode, while
+  the firmware ran at full speed. Menu screens matched their reference images in every pixel. One read takes about 19 ms.
+  In test mode the counter is odd for about half of the time, so a reader must try again until it gets a whole frame
+  ([DR-0020](decisions/DR-0020-encoder-input-override.md)).
 
 **How tests compare a capture:**
@@ -372,5 +381,8 @@ flowchart LR
 
 - **One program, one probe connection.** It holds a single `probe-rs` session for the whole run, and uses it to flash,
-  reset, read the `defmt` log, read the display and operate inputs. Separate tools would compete for the probe.
+  reset, read the `defmt` log, read the display and operate inputs. Separate tools would compete for the probe. Each new
+  connection also stops the firmware for 30 to 60 ms.
+- **Send each write at once.** `probe-rs` holds back writes until the next read. The program calls `flush()` after each
+  write to an input, or a press can start late and last no time at all.
 - **Tests run one at a time, in a fixed order.** This is an ordinary binary with its own list of tests, not `cargo test`
   or `cargo nextest`, which would reconnect to the coaster for every test.
@@ -391,19 +403,32 @@ flowchart LR
 ### 6.2 Operating the release image over SWD
 
-The debug port can write the same pad registers while the firmware runs:
+The debug port can write the pins' control registers while the firmware runs, in the ways that section 4.2 describes:
 
-| Input | Register | Pull low | Let go |
-|---|---|---|---|
-| Encoder A (GPIO23) | `0x400140BC` | `0x3205` | `0x0005` |
-| Encoder B (GPIO24) | `0x400140C4` | `0x3205` | `0x0005` |
-| Button (GPIO25) | `0x400140CC` | `0x3205` | `0x0005` |
+| Input | Register | Low | High | Let go |
+|---|---|---|---|---|
+| Encoder A (GPIO23) | `0x400140BC` | `0x20020005` | `0x30030005` | `0x00000005` |
+| Encoder B (GPIO24) | `0x400140C4` | `0x20020005` | `0x30030005` | `0x00000005` |
+| Button (GPIO25) | `0x400140CC` | `0x00003205` | Let go | `0x00000005` |
+
+**One encoder step:**
+
+1. Before the first step, read the real levels from `GPIO_IN` (`0xD0000004`), and override both lines to those levels.
+2. Change one line to the other level, wait 2 ms, then change the other line. A first is clockwise, B first is
+   anticlockwise.
+3. Wait for the rest of the step's time. At 10 and at 50 steps per second, no step was lost.
+4. Let go only when the overridden levels are the real ones, which is after an even number of steps. Otherwise, letting
+   go counts as another step.
+
+**At start-up.** Firmware sets these registers when it starts, so a press must begin after that. The bootloader reads the
+button immediately after setting it up. The update-mode test therefore resets and halts the processor, and sets a data
+watchpoint on writes to the button's register. When the processor stops there, the test removes the watchpoint, pulls the
+line low, and continues. This needs no address from the bootloader's ELF file. The watchpoint works only if bit 24 of
+`DEMCR` (`0xE000EDFC`) is set.
 
-Firmware sets these registers when it starts, so a press must begin after that. The bootloader reads the button
-immediately after setting it up, so the update-mode test stops at a breakpoint there, pulls the line low, and continues.
-Tests that only need update mode can instead write the bootloader's "update requested" value (`0xE0`) to its state
-sector at `0x10010000`.
+Tests that only need update mode could instead write the bootloader's "update requested" value (`0xE0`) to its state
+sector at `0x10010000`. That has not been tried (OI-0015).
 
-These register values come from the RP2040 definitions in `embassy-rp`. They have not been tried on a coaster, so that is
-the first task in stage 4 (section 11).
+All of the values in the table were tried on a coaster with PCB revision 1
+([DR-0020](decisions/DR-0020-encoder-input-override.md)).
 
 ## 7. On-target tests
````
