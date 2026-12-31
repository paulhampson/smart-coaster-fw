# DR-0030: Free the display's data line at start-up, and limit how long a display write can take

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | BOOT-11, new |
| **Related** | Issue [#81](https://github.com/paulhampson/smart-coaster-fw/issues/81). Open item OI-0017, new. Architecture, sections 3.1, 4, 8.1 and 10. Verification plan, sections 3.2, 7.2 and 9 |

## Context

A reset of the RP2040 does not reset the display. If the reset comes while the display is acknowledging a byte, the display
keeps the I2C data line (SDA) low until it sees another clock pulse. The RP2040 cannot start a transfer while SDA is low.

The driver's blocking write has no time limit, so the bootloader waits for ever at its first write to the display. It
starts neither the application nor update mode. Another reset does not help. Turning the power off and on should.

The application writes to the display in the same way. If SDA is low, its display task stops the storage, monitoring and
application tasks too, because they share an executor. The LEDs and input tasks keep running, so the coaster looks alive
but does not work. New firmware may also not be confirmed, and would then be removed at the next restart.

**Tried on a coaster** on 2026-12-31, with application v2026.1.0. The date of its bootloader is not known, but it
has the same start-up screens as the current one.

- The coaster was already stuck when it was first looked at: SDA low, and still in the bootloader. So the fault has now been
  seen twice. What caused it this time is not known.
- A reset did not help. One clock pulse, a stop condition and a reset did.
- The fault can be made on demand. A debug probe worked the display's pins by hand and stopped in the middle of the
  acknowledge, and the display then held SDA low. After each of two resets the coaster was still in the bootloader 5 s later.

## Decision

Both programs do two things, with the same code. It is a new module, `display_bus`, in `smartcoaster-shared-utils`.

1. **Free the line.** Before I2C is set up, look at SDA. If it is low, send up to 9 clock pulses until it is let go, then a
   stop condition. If it is high, do nothing. If it cannot be freed, log an error and carry on.
2. **Limit each write.** A write to the display that has not finished after 50 ms is given up, and gives an error. The
   longest write, one row of the screen, takes about 12 ms. Both programs already log display errors and carry on.

```mermaid
flowchart TD
    start(["Bootloader or application<br/>starts its display"]) --> low{"SDA low?"}
    low -- no --> setup
    low -- yes --> pulse["Up to 9 clock pulses,<br/>then a stop condition"] --> setup["Set up I2C"]
    setup --> write["Write to the display"] --> done{"Finished<br/>within 50 ms?"}
    done -- yes --> next["Carry on"]
    done -- no --> log["Log an error"] --> next
```

- The driver's asynchronous write can be given up, and its blocking write cannot. The new code runs the asynchronous one
  and looks at the clock while it waits. Each write still blocks its task, as now.
- The display code, the driver crates and the pins do not change.

**Coasters in use** keep their old bootloader, which only a debug probe can replace. No application can help once that
bootloader is stuck, because the application is never started. What a new application does for them:

- It keeps working if the display holds the line after the bootloader has finished with it.
- It never resets the coaster itself, and a panic stops it without a reset. So no planned reset can cause the fault today.
- A new design rule in the architecture says that code which resets the coaster must first let the display transfer finish.
  This matters for features such as BOOT-09 and SET-14. OI-0017 keeps track of it.

## User interface

No new screen, LED pattern or message. The screens keep their design.

| Case | Now | After |
|---|---|---|
| The display holds SDA low at a reset, and lets go when it is clocked | The old picture stays. Nothing starts | The normal start-up screens |
| The display never lets go | The old picture stays, or the screen is dark. Nothing starts | The screen is the same, but the application or update mode runs. LEDs, input, weighing and the history work |

## Why this option

- Freeing the line cures the fault that was seen: one clock pulse was enough. The display then works as normal.
- The time limit covers what pulses cannot cure, such as a damaged display. The two parts do not depend on each other.
- All the new logic works with any pins and any I2C driver, so it can be tested on a computer.

A trial build that was not kept added 1.1 KB of flash to the bootloader. That leaves about 7.5 KB free. Static RAM grew by
16 bytes.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work, no risk | The coaster appears dead until the power is turned off |
| Only free the line | Smallest change. Cures the fault that was seen | A damaged display would still stop the coaster |
| Only limit writes | Simple | The application would start, but the display would not work until the power is turned off |
| Change only the bootloader | Smaller change | If the line cannot be freed, the application starts and then stops at its own first write |
| Start the application without waiting for the display task | The display cannot delay the start | Both run on one processor, and a blocking write stops everything else |
| Start a watchdog in the bootloader | Also catches other faults | A reset does not free the display, so the coaster would restart for ever |
| Write our own I2C driver code with a time limit | No use of the asynchronous driver | More code that depends on the RP2040 and cannot be tested on a computer |
| Make the application write to the display less often, by skipping unchanged frames or using a faster bus | An unexpected reset is less likely to hit a transfer, which helps coasters with an old bootloader | It only lowers the odds, and nothing in the released application resets the coaster. Skipping frames also means that a disturbed picture is not repaired. It can be a change of its own |
| Let the application replace the old bootloader | Would cure coasters in use | A power cut while it is written leaves a coaster that only a debug probe can repair |

## Consequences

- If the line cannot be freed, the bootloader's start takes up to about 0.3 s longer, and each redraw in the application
  costs 50 ms. A normal redraw takes at least 92 ms.
- If the line is stuck while the application runs, the picture freezes until the line is let go or the coaster restarts. The
  line is freed only at a start.
- `smartcoaster-shared-utils` gains `embassy-time`, `embedded-hal` (versions 0.2 and 1.0) and `embedded-hal-async`. All of
  them are already in both programs. There is no new dependency.
- Stored data and the update protocol do not change.
- The bootloader change reaches only coasters whose bootloader is written with a debug probe.

## Benefits

- The coaster starts after any reset, with a working display in the case that was seen.
- A broken display no longer stops weighing, history or firmware updates.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The new bootloader does not start the application on a real coaster | Unlikely, serious | The smoke job on the bench, and the check below |
| A healthy write is given up because higher-priority tasks delay it | Very unlikely. One frame is lost, and the next redraw repairs it | The limit is four times the longest write. Those tasks run for well under 10 ms at a time |
| The I2C hardware does not work again after a write was given up | Possible, minor. The display stays frozen until a restart | Tried on the bench: hold the line while the application runs, let go, and see whether the display comes back |
| The pulses make the display show something wrong | Very unlikely, minor | They come only when SDA is low. The stop condition ends the old transfer, and the screen is then set up again |
| Clock or data is shorted by a hardware fault | Rare | The pulses stop after 9, and the time limit applies |

## Verification

Written first, and seen to fail.

| Test | Requirement |
|---|---|
| **UT-BUS:** a simulated display that holds the line for 1 to 9 pulses is freed, and sees a stop condition. No more pulses are sent than needed | BOOT-11 |
| **UT-BUS:** a line that is never let go, or a clock line held low, is reported and does not wait for ever. A free line gets no pulses | BOOT-11 |
| **UT-BUS:** a write that never finishes gives an error within the limit. A write of the longest length is not given up. Data and other errors pass through unchanged | BOOT-11 |
| **UT-BUS:** the `sh1106` driver starts, draws and carries on with a bus on which no write finishes | BOOT-11 |

**On a coaster, through the bench:** the debug probe works the pins by hand, so that the display holds SDA low, and then
resets the RP2040. The old bootloader must stop and the new one must start the application with a working display. SDA is
also held low while the application runs, to see that the other tasks carry on. This becomes RT-10 when the on-target tests
are written.

**Not tested:** update mode with a stuck display, and a line that stays stuck while the bootloader runs. The probe
cannot hold the line then, because the firmware sets up the pins again when it starts.

## Changes to grounding documents

The UI specification does not change. Applied after approval.

````diff
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
 | BOOT-10 | The bootloader shall reject an image that is too large before the transfer starts. | Planned | Review. Today the write fails part-way and the device resets. |
+| BOOT-11 | After any reset, the device shall start the application or update mode, and the application shall keep working, even if the display does not answer or holds its data line low. | Implemented | `display_bus.rs` in `smartcoaster-shared-utils`. Bootloaders up to release v2026.1.0 can still stop until the power is turned off. |
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
-        utils["smartcoaster-shared-utils<br/>message and bootloader screens"]
+        utils["smartcoaster-shared-utils<br/>message and bootloader screens,<br/>display bus protection"]
@@ section 4, "Things to know"
   second, but the bus allows only about 10. The other low-priority tasks wait during each frame.
+- **A display that does not answer cannot stop the coaster.** A reset can leave the display holding the I2C data line low.
+  Before the bootloader and the application set up I2C, they free the line with clock pulses. A write that has not finished
+  after 50 ms is given up and logged. The code is `display_bus` in `smartcoaster-shared-utils`.
@@ section 8.1, after "The new firmware is installed and started in the same boot, with no restart in between."
+Bootloaders up to release v2026.1.0 wait for ever if the display holds its data line low at a reset. Only turning the
+power off and on helps. Newer ones free the line first (section 4).
@@ section 10
 - **Keep critical sections and blocking calls short,** particularly in high-priority tasks.
+- **Finish the display transfer before a planned reset.** Reset from a task at the same priority as the display task,
+  because its writes block that level. A reset in the middle of a transfer can leave the display holding its data line
+  low, and older bootloaders then do not start the application.
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ section 3.2
 | UT-UTIL | Shared drawing helpers | Text fitting and alignment |
+| UT-BUS | Display bus protection | Data line held for 1 to 9 clock pulses, for ever, or not at all; clock line held; a write that never finishes; the longest write is not given up |
@@ section 7.2
 | RT-09 | USB identity | The coaster appears as a serial device with the expected names |
+| RT-10 | Display holds its data line | Over SWD, work the display pins by hand until the display holds SDA low, then reset. The application starts and the screen is right. With SDA pulled low while the application runs, the other tasks keep running |
@@ section 9, Bootloader
 | BOOT-07 | UT-MSG, UT-HOST, XFR, ST-2 | RT-04 |
+| BOOT-11 | UT-BUS | RT-10 |
````

New open item:

| ID | Item |
|---|---|
| OI-0017 | Bootloaders up to release v2026.1.0 stop if a reset leaves the display holding its data line low. Nothing in the released application resets the coaster. When something does, such as BOOT-09, SET-14 or a reset command in a test image, check that it follows the rule on planned resets in section 10 of the architecture. |
