# DR-0010: Record what the display is sent, and compare every screen with a reference image

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-30 |
| **Approved by** | *Waiting for the developer* |
| **Requirements** | None changed. Tests cover WGH-02, TGT-02, DSP-01, DSP-03 to DSP-07, DSP-09, SET-03 to SET-05, SET-09, SET-10, SET-12, TIM-02, BOOT-02, SYS-02 and SYS-03 |
| **Related** | Verification plan, change T6 and tests UI-MON, UI-MENU, UI-SET and UI-BOOT. Follows [DR-0007](DR-0007-unit-tests-in-ci.md) and [DR-0008](DR-0008-hardware-traits.md). Bugs [#13](https://github.com/paulhampson/smart-coaster-fw/issues/13), [#19](https://github.com/paulhampson/smart-coaster-fw/issues/19), [#32](https://github.com/paulhampson/smart-coaster-fw/issues/32), [#37](https://github.com/paulhampson/smart-coaster-fw/issues/37), [#38](https://github.com/paulhampson/smart-coaster-fw/issues/38), [#39](https://github.com/paulhampson/smart-coaster-fw/issues/39) |

## Context

Nothing checks how the screens look. A change to a font, a shared helper or a dependency can move or cut off text, and
nobody notices until it is on a coaster. The verification plan asks for two things:

- **A display recorder** (T6, section 5) in the firmware, so that a test can see the screen of a real coaster.
- **Golden images** (section 3.4): every screen is compared with a stored PNG in CI.

What limits the choice:

- No coaster is available for this work, so changes to the firmware must be small and easy to check by reading.
- Screens have open bugs. The images must record what the firmware does today, and the bugs must stay visible.
- The bootloader crate does not build for a computer, so its screens cannot be tested where they are.

A trial captured 129 screens. It confirmed the bugs above, and found three new ones, which were given issues while this record was being reviewed:

| New bug | Seen in the trial |
|---|---|
| [#37](https://github.com/paulhampson/smart-coaster-fw/issues/37): in the settings menu, a highlighted item can ignore a press | On opening *Device & System*, *LED Brightness* is highlighted, but pressing does nothing until the encoder is turned one step, which moves nothing on the screen. The same happens after turning back past a heading. The menu's real position is on the heading, which the drawing code hides |
| [#38](https://github.com/paulhampson/smart-coaster-fw/issues/38): monitoring layout 1 cuts off `ml today` at 10,000 ml or more | The value needs a fifth digit, and pushes the end of the label past the edge |
| [#39](https://github.com/paulhampson/smart-coaster-fw/issues/39): the number on the target screens is 8 pixels right of centre | The first digit is drawn one place too far right |

## Decision

Add the recorder to the application, and tests that compare every screen in section 3.4 with a reference image. No screen
changes.

```mermaid
flowchart LR
    subgraph both["Same code on the coaster and in the tests"]
        dm["DisplayManager<br/>and screens"] --> gm["sh1106<br/>GraphicsMode"] --> rec["Recorder"]
    end
    rec -- "coaster" --> i2c["sh1106 I2cInterface"] --> panel["Display"]
    rec --> mir["DisplayMirror"]
    mir -- "tests" --> cmp{"Same as the<br/>stored PNG?"}
    cmp -- no --> fail["CI fails and uploads<br/>expected, actual, difference"]
    cmp -- yes --> pass["Pass"]
    mir -. "coaster, later" .-> swd["Debug probe or<br/>USB test commands"]
```

**1. Recorder.** `Recorder` in `smartcoaster-core` implements the `sh1106` crate's own `DisplayInterface` trait and wraps
the real one. It passes each call on, then copies what the display accepted to a `DisplayMirror`: a frame counter that is
odd while a frame is being written, on or off, contrast, and 1024 bytes of pixels, in a fixed layout. The application
holds it in a static named `DISPLAY_MIRROR`. It uses atomics, so it needs no `unsafe` code and no lock.

**2. Bootloader screens.** The bootloader's messages and the function that draws them move, unedited, to
`smartcoaster-shared-utils`, where UI-BOOT can test them. One debug log line, `Button held display`, is dropped. The
bootloader gets no recorder.

**3. Golden tests.** Four test programs in `smartcoaster-core/tests`. Application screens are reached by sending the real
`DisplayManager` the messages it gets on a coaster. Date, version and commit are fixed.

| Test | Screens |
|---|---|
| UI-MON | Waiting and scale error. Five layouts with typical, zero, maximum and over-target values, with nothing drunk of the largest target, vessel removed, final hour, and hourly target |
| UI-MENU | Every item highlighted, and every option of each selector |
| UI-SET | Every field of the target, time and date screens, highlighted and being edited, with Save and Cancel. Confirmation, calibration steps, test mode, heap, About, start-up, errors |
| UI-BOOT | Every message, with small and large chunk counts |

Images are in `smartcoaster-core/tests/golden`, at one pixel per pixel, about 1.2 KB each. A test reports every
difference, not just the first. A missing image, or one that no screen uses, is also a failure.

**4. `cargo xtask update-golden`** rewrites the images from the current code. It refuses to run in CI.

**5. Open bugs.** An image records what is drawn today, so CI notices any change. For each bug that shows on a screen,
a separate test checks the correct behaviour and is marked as an expected failure, as section 8.3 says:

| Issue | Correct behaviour that is checked |
|---|---|
| #13 | The display stays on for as long as the timeout that the menu shows |
| #19 | Nothing on the heap screen is outside the display |
| #32 | Text on the message, confirmation and bootloader screens is centred |
| #37 | Pressing a highlighted menu item always acts on it |
| #38 | Nothing on monitoring layout 1 is outside the display with a total of 10,000 ml |
| #39 | The number and its unit are centred |

#20 (`ml/hr` or `ml/hour`) is an enhancement, not a bug, so it gets no mark.

**6. PNG files** are written by about 60 lines of test code, without compression. No dependency is added.

**7. CI.** The `unit and component` job already runs these tests. It gains one step, which uploads the images of a failed
comparison with the `upload-artifact` action that other jobs use.

## Why this option

- The tests go through the real display manager and driver, so they also check titles, values and the order of messages.
- Wrapping `DisplayInterface` needs no new dependency, and the driver's own I2C code is not touched.
- Separate tests for bugs keep every screen under exact comparison, including the ones with bugs.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work, no RAM | Visual changes stay unnoticed, and on-target tests cannot see the screen |
| Record on the I2C bus, below the driver's I2C code | Also checks that code | Needs `embedded-hal` 0.2 as a direct dependency beside 1.0. It would check only a crate we do not change |
| Draw each screen straight into a test image, with no recorder | Simpler tests | Skips the display manager and driver, and T6 is needed on the coaster anyway |
| Store the *correct* image for a screen with a bug, and mark that test as failing | One test per screen | Someone would have to draw the image by hand. Until the fix, any other change to that screen goes unnoticed |
| Use the `png` crate | Reads any PNG, smaller files | A dependency to review, for files that only our own code writes |
| Leave the bootloader screens for the later change that makes the bootloader testable | No bootloader change now | Section 3.4 would stay incomplete. Moving the drawing code is small |
| Leave the recorder out of the release image | Saves about 1 KB of RAM | The plan checks the release image over the debug probe, which needs it |
| Use the images in the UI specification too | One set of pictures | Those are three times larger, for reading. It can be done later |

## Consequences

- Any change to what a screen shows fails CI until its image is updated, so the pull request shows it.
- A fix to a marked bug also changes images. It needs `update-golden` and the mark removed.
- Application: 944 bytes more flash and 1,096 bytes more static RAM (33,740 in total, 3.4% more; CI allows 10%).
  Bootloader: 84 bytes more flash and 16 bytes less RAM. *Measured in the trial.*
- Each redraw also copies 1024 bytes. That is far less than the 92 ms the I2C transfer takes. *Not measured.*
- No change to stored data, the update protocol, LEDs or what users see.

## Benefits

- Every screen is checked on every pull request, in under a second once built.
- On-target tests can later read the screen from either image, and share these reference images.
- Three bugs are found that reading the code had not shown.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The recorder disturbs the real display | Unlikely, serious | It forwards first and returns the display's own result. Tests compare every byte passed on. Try the screens on a coaster before the next release |
| The compiler removes the static, because the firmware never reads it | Possible, minor | It is marked as used, and the build is checked for the symbol. Reading it with a probe is untried, and will be an open item |
| A bootloader change has a fault, and coasters keep their bootloader | Unlikely, serious | The code moves unedited, and every message has an image. Released coasters are not affected |
| Someone runs `update-golden` without looking at the result | Possible, minor | The images are in the pull request, and `AGENTS.md` says to look at each one |
| An intended change to a shared font or helper changes many images | Certain now and then, minor | That is the purpose. The command updates them together |

## Verification

- Recorder tests are written first: every byte is passed on, 8,192 pixels match what was drawn, the 2-column offset is
  removed, the counter is odd during a frame, a frame cut short by a display error is never given out, and on, off and
  contrast are followed.
- The golden tests are seen to fail with no images, and with a changed pixel, a missing image and an unused image.
- The PNG code is checked by reading its files with another program.
- Each marked test is seen to fail at its marked check, and to pass with a trial fix.
- Both firmware images are built, and all static checks run.
- **Not tested:** nothing is run on a coaster, so neither the real display through the recorder nor reading
  `DISPLAY_MIRROR` with a probe is checked. The driver's I2C code is not covered.

## Changes to grounding documents

No requirement text or status changes. Applied after approval.

```diff
diff --git a/AGENTS.md b/AGENTS.md
index 2622b33..7eb693f 100644
--- a/AGENTS.md
+++ b/AGENTS.md
@@ -130,2 +130,3 @@ Dependencies already in use when this rule was added have not been reviewed.
 | Build the web page module | `cargo xtask wasm --release` |
+| Accept an intended change to a screen | `cargo xtask update-golden`, then look at each changed image |
 | Check formatting | `cargo fmt --all --check` |
diff --git a/docs/ARCHITECTURE.md b/docs/ARCHITECTURE.md
index 1d346de..a034aaf 100644
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ -120,3 +120,3 @@ flowchart TD
         msgs["smartcoaster-messages<br/>update protocol"]
-        utils["smartcoaster-shared-utils<br/>message screen drawing"]
+        utils["smartcoaster-shared-utils<br/>message and bootloader screens"]
     end
@@ -158,3 +158,3 @@ The modules are in `smartcoaster-core`. The last column shows what the applicati
 | `drink_monitor` | Turns weight changes into consumption, rates and targets, and writes the consumption log. | - |
-| `hmi` | Encoder and button input, the display manager and all screens. | - |
+| `hmi` | Encoder and button input, the display manager and all screens. `Recorder` keeps a copy of what the display was sent, for tests. | `DISPLAY_MIRROR`, which holds that copy |
 | `led` | Draws LED animations and sends them to the LED ring. | `Ws2812Output`, which sends colours to the LED ring |
@@ -973,2 +973,3 @@ A hard fault in the bootloader resets the device.
 update tools send. `cargo xtask size` checks the built firmware against its flash limits and static RAM baseline.
+`cargo xtask update-golden` rewrites the reference images of the screens.
 
@@ -982,3 +983,3 @@ flowchart TD
         st["static<br/>format, lint, dependencies"]
-        ut["unit and component<br/>unit tests"]
+        ut["unit and component<br/>unit tests, screen images"]
         fw["build<br/>bootloader, application, size check"]
@@ -1017,3 +1018,4 @@ The application records its version, git commit and tag at build time with the `
 - **Testing:** CI runs unit tests for `smartcoaster-core`, the messages, the host session and the shared drawing helpers.
-  The application and bootloader crates have no automated tests yet. [VERIFICATION_PLAN.md](VERIFICATION_PLAN.md)
+  It also compares every screen, including those of the bootloader, with a reference image. The application and
+  bootloader crates have no automated tests yet. [VERIFICATION_PLAN.md](VERIFICATION_PLAN.md)
   describes the full plan.
@@ -1043,2 +1045,4 @@ The application records its version, git commit and tag at build time with the `
 6. Add a menu item that requests `ChangeState`.
+7. Add the screen to the `golden_` tests in `smartcoaster-core/tests`. Run `cargo xtask update-golden` and look at the new
+   images.
 
@@ -1049,2 +1053,3 @@ The application records its version, git commit and tag at build time with the `
 3. For new data, add an entry to `DrinkMonitoringUpdate` and a field to `MonitoringData`.
+4. Raise the number of layouts in `golden_monitoring.rs`, and run `cargo xtask update-golden`.
 
diff --git a/docs/REQUIREMENTS.md b/docs/REQUIREMENTS.md
index 4b7ea94..dceff1a 100644
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
@@ -154,3 +154,3 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 | BOOT-01 | Holding the encoder button for 2 s at power-on shall start update mode; releasing it early shall start the application. | Implemented | `BL/main.rs` |
-| BOOT-02 | The display shall show update progress: hold prompt, waiting, chunks transferred, installing. | Implemented | `BL/display.rs` |
+| BOOT-02 | The display shall show update progress: hold prompt, waiting, chunks transferred, installing. | Implemented | `BL/display.rs`, `bootloader_screens.rs` in `smartcoaster-shared-utils` |
 | BOOT-03 | In update mode the device shall appear as a USB serial device and accept firmware over it. | Implemented | `BL/usb/firmware_downloader.rs` |
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
index 9ed7797..4327977 100644
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -69,4 +69,4 @@ Three decisions shape the plan:
   ST-6. The `unit and component` job runs UT-MSG, UT-HOST and UT-UTIL, and parts of UT-WGH, UT-SET, UT-LOG, CT-HMI,
-  CT-RTC, CT-LED, CT-STO, CT-MON and UI-SET (without images).
-- T1 to T3 (section 2) are done. All the application logic is in `smartcoaster-core`.
+  CT-RTC, CT-LED, CT-STO and CT-MON. It also compares every screen in section 3.4 with its reference image.
+- T1 to T3 and T6 (section 2) are done. All the application logic is in `smartcoaster-core`.
 - `smartcoaster-core`, `smartcoaster-messages`, `smartcoaster-host-core` and `smartcoaster-shared-utils` build and run
@@ -166,3 +166,7 @@ Each test runs one real task with fake neighbours and the virtual clock.
 - The real screen code draws into the display recorder, and the result is compared with a stored PNG. Every pixel must
-  match.
+  match. A missing image, or one that no screen uses, is a failure.
+- Application screens are reached through the real `DisplayManager`, with the messages it gets on the coaster.
+- Reference images record what the firmware does today, bugs included. If a screen has an open bug, another test checks
+  the correct behaviour and is marked as an expected failure (section 8.3). A fix therefore removes the mark and changes
+  the image.
 - A failure uploads the expected image, the actual image and a highlighted difference.
@@ -270,3 +274,4 @@ with the stored calibration.
 
-A **recorder** sits between the `sh1106` driver and the I2C bus. It forwards everything and keeps a copy of what was sent.
+A **recorder** sits between the `sh1106` driver and its I2C interface. It forwards everything and keeps a copy of what the
+display accepted.
 
@@ -284,6 +289,7 @@ flowchart LR
 - **What it stores:** 1024 bytes of pixels, a frame counter, on/off state and contrast, in a fixed, unmangled static.
-  The test program finds its address in the ELF file.
+  The test program finds its address in the ELF file. `DisplayMirror` in `smartcoaster-core` documents the layout.
 - **In both images:** it costs about 1 KB of RAM and lets the release image be checked over SWD while it runs.
 - **Whole frames only:** the counter is odd while a frame is being written and even when it is complete. A reader accepts
-  a frame only if the counter is even and the same before and after reading.
+  a frame only if the counter is even and the same before and after reading. If the display stops answering part-way
+  through a frame, the counter stays odd until the next complete one.
 - **Transfer:** `display dump` sends 16 lines of 64 bytes in hexadecimal, each with the usual CRC. That is about
```
