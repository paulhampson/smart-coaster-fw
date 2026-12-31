# DR-0043: Time the button hold at power-on by the clock, and draw the hold message once

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-31 |
| **Approved by** | *Name and date, once approved* |
| **Requirements** | BOOT-01. Its status does not change |
| **Related** | Issue [#67](https://github.com/paulhampson/smart-coaster-fw/issues/67), found in [DR-0020](DR-0020-encoder-input-override.md). The button check came from [DR-0016](DR-0016-requirement-coverage-check.md) |

## Context

BOOT-01 says that holding the button for 2 s at power-on starts update mode. The released v2026.1.0 bootloader needs
4.56 s, and starts the application if the button is let go after 2.5 s.

The current bootloader, which has not been released, does the same. It was built from commit `a8998b5` and measured on a
coaster with a debug probe, which held the button's line low from start-up. The times come from the coaster's own timer:

| Button | Result |
|---|---|
| Held, 3 tries | Update mode after 4.553, 4.551 and 4.557 s |
| Let go after 2.5 s | The application started |
| Let go after 1.0 s | The application started |

**The cause.** The check waits 50 ms, asks for the hold message and reads the button, 40 times over. 40 waits of 50 ms are
2 s only if nothing else takes time. But each request redraws the whole screen, and the drawing blocks the processor. It
sends about 1,080 bytes over a 100 kHz bus, which takes at least 97 ms. The next check has to wait for it, so each of the
40 steps takes as long as one drawing. 4.56 s divided by 40 is 114 ms.

This explains the measured time, but the time of one drawing was not measured by itself. The repeat on a coaster, with the
fix, will confirm the cause.

The test of the check did not find this, because drawing takes no time in it.

## Decision

Measure the hold with the clock, from the first time that the button is read, and ask for the hold message once.

```mermaid
flowchart TD
    first{"Button<br/>pressed?"} -- "No" --> app(["Start the application"])
    first -- "Yes" --> note["Note the time"] --> wait["Wait 50 ms, or until 2 s<br/>if that is sooner"]
    wait --> msg["First time only:<br/>show the hold message"] --> read{"Still<br/>pressed?"}
    read -- "No" --> app
    read -- "Yes" --> time{"2 s since the<br/>noted time?"}
    time -- "No" --> wait
    time -- "Yes" --> update(["Update mode"])
```

- The first request still comes after the first wait. The display task needs that wait to start, and would miss an earlier
  request.
- The button is still read every 50 ms, so letting go is noticed as fast as today or faster.
- **Instructions** will say to hold the button until the screen shows `Waiting for new firmware transfer`. That is right
  for old and new bootloaders. Coasters in use keep their old bootloader, and still need about 4.6 s.

## User interface

No screen looks different. Only the time that the second one stays changes. These pictures come from the real screen code.

| | Button pressed at power-on | Update mode |
|---|---|---|
| Screen, now and after | ![Hold message](../images/ui/boot-2.png) | ![Waiting for firmware](../images/ui/boot-3.png) |
| Now | Shown until about 4.6 s, and redrawn all the time | Starts at about 4.6 s |
| After | Shown until 2 s, and drawn once | Starts at 2 s |

Letting go before that starts the application, as today. The LEDs, the web page and the command-line tool do not change.

## Why this option

- The hold is right however long the drawing takes, also if the screen or its bus changes later.
- Drawing the same picture 40 times has no use. Without it, the processor is free to read the button on time.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | The bootloader does not change | BOOT-01 is not met, and RT-03 would fail |
| Change BOOT-01 to about 4.6 s | No code change | A long hold with no reason for it. The time would still depend on the drawing |
| Draw once, and keep counting waits | Smallest change | The one drawing still adds about 0.06 s, and anything slow added later brings the bug back |
| Use the clock, and keep redrawing | Also gives about 2 s | The button would be read only every 114 ms, and the end could be up to one drawing late |
| Run the screen's bus at 400 kHz | Every bootloader screen is faster | The hold would still depend on the drawing. It would have to be checked on every kind of screen |

## Consequences

- `button_check.rs` in `smartcoaster-bootloader-core` changes, and `main.rs` in the bootloader only if the check's
  interface needs it.
- Coasters get the fix only when their bootloader is replaced with a debug probe. An update over USB replaces only the
  application.
- The README, which says "more than 2 seconds", and the UI specification get the new instruction.
- Stored data, the update protocol, the host tools and dependencies do not change. The bootloader's version is not raised
  here (OI-0016).

## Benefits

- Update mode starts when the documents say it does.
- The instruction works for every coaster.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The only request for the hold message is lost, and the screen stays blank until 2 s | Unlikely, minor | It is sent after the first wait, when the display task is listening. Nothing else is sent before 2 s |
| Someone starts update mode by accident, because the hold is shorter | Unlikely, minor | 2 s is what BOOT-01 asks for. Removing power leaves update mode, and the firmware is kept |

## Verification

**XFR** (BOOT-01), in `tests/button_check.rs`. The fake display will take 114 ms of the test's clock for each drawing, as a
coaster does. These are written first:

- Holding for 2 s starts update mode at 2 s. With the present code this should take 4.56 s, and so fail.
- Letting go after 2.5 s is too late to stop it. With the present code the application starts, and so this fails.
- The hold message is asked for exactly once. This fails with the present code.
- Letting go early still starts the application, with drawing that takes time.

**On a coaster:** the measurement above is repeated with the fixed bootloader, held and let go early, through a debug
probe.

**Not covered:** a finger on the button, power switched on instead of a reset, and what the panel shows. RT-03 will compare
the screens.

## Changes to grounding documents

**Requirements**, section 9. The check moved in DR-0016, and the row still names the old file:

```diff
-| BOOT-01 | Holding the encoder button for 2 s at power-on shall start update mode; releasing it early shall start the application. | Implemented | `BL/main.rs` |
+| BOOT-01 | Holding the encoder button for 2 s at power-on shall start update mode; releasing it early shall start the application. | Implemented | `button_check.rs` in `smartcoaster-bootloader-core`. The bootloader of release v2026.1.0 needs about 4.6 s. |
```

**UI specification**, section 9.1:

```diff
-Hold the button while powering on, and keep holding it for 2 s (BOOT-01).
+Hold the button while powering on, and keep holding it until `Waiting for new firmware transfer` is shown. That takes 2 s
+(BOOT-01). Coasters with the bootloader of release v2026.1.0 need about 4.6 s.
```

**Verification plan**, section 3.5, in the row for XFR:

```diff
-Also the button check at power-on, on a fake pin |
+Also the button check at power-on, on a fake pin, with a screen that takes time to draw |
```

The architecture does not change. It already says 2 s.
