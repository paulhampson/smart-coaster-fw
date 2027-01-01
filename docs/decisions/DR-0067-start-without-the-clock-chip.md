# DR-0067: Free the clock chip's data line at start-up, and limit how long a clock transfer can take

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2027-01-01 |
| **Approved by** | Paul Hampson, 2027-01-01 |
| **Requirements** | BOOT-11, changed to cover the clock chip |
| **Related** | Issue [#119](https://github.com/paulhampson/smart-coaster-fw/issues/119). Follows [DR-0030](DR-0030-start-without-the-display.md), which does the same for the display. Architecture, sections 3.1, 4 and 10. Verification plan, sections 3.2, 3.3, 7.2 and 9 |

## Context

A reset of the RP2040 does not reset the clock chip (DS3231). If the chip is in the middle of a transfer, it can keep the
I2C data line (SDA, GPIO2) low until it sees another clock pulse. The RP2040 cannot start a transfer while SDA is low.

The clock task makes a blocking transfer as soon as it starts, and the driver gives that no time limit. The LEDs, the
button, the encoder and the scale share an executor with the clock task, so none of them runs. That executor interrupts
everything else, so the screen and the storage do not run either.

This was caught once, on a coaster with a debug probe. SDA was low, SCL was high, and the processor was always found in the
clock task's first write. A reset did not help. One clock pulse and a stop condition did. What made the chip hold the line
is not proven. The likely cause is a reset in the middle of a clock transfer.

Turning the power off may not help either, because the clock chip can have a backup battery. This has not been tried.

A clock chip that is missing, and leaves the line high, is not a problem. The transfer fails at once, and the application
logs the error and carries on.

## Decision

Protect the clock's bus in the same way as the display's, with the same code.

1. **Free the line.** Before I2C is set up, look at SDA. If it is low, send up to 9 clock pulses until it is let go, then a
   stop condition. If it is high, do nothing. If it cannot be freed, log an error and carry on.
2. **Limit each transfer.** A transfer with the clock chip that has not finished after 3 ms is given up, and gives an
   error. The clock task already handles errors, and tries again each second.

```mermaid
flowchart TD
    start(["Clock task starts"]) --> low{"SDA low?"}
    low -- no --> setup
    low -- yes --> pulse["Up to 9 clock pulses,<br/>then a stop condition"] --> setup["Set up I2C"]
    setup --> read["Transfer with the clock chip"] --> done{"Finished<br/>within 3 ms?"}
    done -- yes --> share["Share the time"] --> wait
    done -- no --> log["Report 'Clock not answering'"] --> wait["Let the other tasks run<br/>until the next second"] --> read
```

- **Why 3 ms:** the longest transfer, reading the date and time, takes about 1 ms at 100 kHz. Nothing at a lower priority
  can delay it. 3 ms is also shorter than one LED frame (4.2 ms) and the 4 ms that the inputs are debounced for.
- **Shared code:** `display_bus` in `smartcoaster-shared-utils` becomes `i2c_bus`, because it now serves both buses.
  `TimeLimited` gets its limit from the caller. It also gains the `embedded-hal` 1.0 I2C trait, which the clock driver
  uses. The display keeps its limit of 50 ms.
- **The bootloader** uses the renamed module, and otherwise does not change. It does not use the clock chip.

## User interface

No new screen, LED pattern or message. The designs stay the same.

| Case | Now | After |
|---|---|---|
| The clock chip holds SDA low at a start, and lets go when it is clocked | The screen keeps the bootloader's last picture. The LEDs stay off, and the button does nothing | Normal start, with the right time |
| The clock chip never lets go | The same | The coaster starts and works as it does today with no clock chip. The error log shows `Clock not answering` |

## Why this option

- Freeing the line cures the fault that was seen, and the clock then works as normal.
- The time limit covers what pulses cannot cure, such as a damaged chip. The two parts do not depend on each other.
- It reuses code that is tested on a computer and has been tried on a coaster.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work, no risk | The coaster appears dead, and perhaps stays so without power |
| Only free the line | Smallest change. Cures the fault that was seen | A damaged clock chip would still stop the coaster |
| Only limit transfers | Simple | The coaster would start, but with no time until something clocks the chip. Totals and history depend on the time |
| Also free the line while the application runs, after a transfer was given up | The clock would come back without a restart | The I2C driver holds the pins, so it has to be taken down and set up again, in code that only a coaster can test. The fault has only been seen at a start. It can be added later |
| Make the clock transfers asynchronous, so that other tasks run while they wait | A stuck bus would cost the other tasks nothing | The clock driver has only a blocking interface. It would need a new driver |
| Move the clock task to the low-priority executor | LEDs and input would keep running | Without a time limit, the screen and storage would still stop. SYS-04 asks for the high priority |
| Write a second copy of the protection for the clock | `display_bus` keeps its name | The same logic would be in two places |

## Consequences

- If the line cannot be freed, the start takes about 10 ms longer. After that, the other tasks wait 3 ms once a second.
  One LED frame can be late, and an encoder step could be missed at very fast turning.
- Without a working clock, the time counts from 1970 until the clock answers, and drinks are recorded with that time. This
  is the same as today with a missing clock chip, and does not change here.
- If the line gets stuck while the application runs, the time stops until the chip lets go or the coaster restarts.
- Stored data, the update protocol, the host tools and the pins do not change.
- `ds323x`, already used by the application, becomes a development dependency of `smartcoaster-shared-utils`, for its
  tests. There is no new dependency in the workspace.
- Coasters in use get the fix with an ordinary update. Their bootloader does not matter.

## Benefits

- The coaster starts after any reset, with the right time in the case that was seen.
- A broken clock chip no longer stops the scale, screen, LEDs, input or history.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The asynchronous transfer, which replaces the blocking one underneath, does not work with the real clock chip | Unlikely, serious | Read and set the clock on a coaster |
| A healthy transfer is given up | Very unlikely. One second without a new time, or a change of time that is lost and logged | The limit is three times the longest transfer. Watch the error log on a coaster |
| The I2C hardware does not work again after a transfer was given up | Possible, minor. The time stays frozen until a restart | Hold the line on a coaster while the application runs, let go, and see whether the time comes back |
| The pulses change something in the clock chip | Very unlikely, minor | They come only when SDA is low, which means that the chip is sending data or an acknowledge. The stop condition then ends the transfer |

## Verification

Written first, and seen to fail.

| Test | Requirement |
|---|---|
| **UT-BUS:** the `ds323x` driver, on a bus where no transfer finishes, gives an error within the limit for the set-up, for reading and for setting the time. The bus works again afterwards | BOOT-11 |
| **UT-BUS:** reading and setting the time are not given up when they take twice as long as they should. Data and other errors pass through unchanged | BOOT-11 |
| **CT-RTC:** the clock task starts on a bus where no transfer finishes. Another task on the same executor keeps running, the error is logged, and the time is shared once the bus works | BOOT-11 |

The existing UT-BUS tests already show that a held line is freed. The code that joins the parts together is in `main.rs`,
which only a coaster can run.

**On a coaster, through the bench,** with the debug probe working the clock's pins by hand:

1. Start a read, stop in the middle of a bit so that the clock chip holds SDA low, and reset. The image from before this
   change must stop, and the new one must start with the right time.
2. Hold SDA low while the application runs, and then let go. The other tasks keep running, and the time comes back.
3. Set and read the time.

This becomes RT-11 in the verification plan, for the on-target test program to take over later.

**Not tested:** a clock chip that holds the line for ever from the start. The probe cannot hold it then, because the
firmware sets up the pins again. The power-off case is not tested either, because the bench cannot switch the power.

## Changes to grounding documents

The UI specification does not change. Applied after approval.

````diff
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
@@ DSP-18, last column
-`CORE/hmi/display.rs`, `display_bus.rs` in `smartcoaster-shared-utils`
+`CORE/hmi/display.rs`, `i2c_bus.rs` in `smartcoaster-shared-utils`
@@
-| BOOT-11 | After any reset, the device shall start the application or update mode, and the application shall keep working, even if the display does not answer or holds its data line low. | Implemented | `display_bus.rs` in `smartcoaster-shared-utils`. Bootloaders up to release v2026.1.0 can still stop until the power is turned off. |
+| BOOT-11 | After any reset, the device shall start the application or update mode, and the application shall keep working, even if the display or the clock chip does not answer or holds its data line low. | Implemented | `i2c_bus.rs` in `smartcoaster-shared-utils`. Bootloaders up to release v2026.1.0 can still stop because of the display, until the power is turned off. |
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ section 3.1
-        utils["smartcoaster-shared-utils<br/>message and bootloader screens,<br/>display bus protection"]
+        utils["smartcoaster-shared-utils<br/>message and bootloader screens,<br/>I2C bus protection"]
@@ section 4, "Things to know"
-  after 50 ms is given up and logged. The code is `display_bus` in `smartcoaster-shared-utils`.
+  after 50 ms is given up and logged. The code is `i2c_bus` in `smartcoaster-shared-utils`.
+- **Nor can a clock chip that does not answer.** The application protects the clock's bus in the same way. The limit is
+  3 ms, because a clock transfer blocks the high-priority tasks. If the line gets stuck later, the time stops until the
+  clock chip lets go or the coaster restarts.
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ section 3.2
-| UT-BUS | Display bus protection | Data line held for 1 to 9 clock pulses, for ever, or not at all; clock line held; a write that never finishes; the longest write is not given up; one screen fits into the time between redraws |
+| UT-BUS | Display and clock bus protection | Data line held for 1 to 9 clock pulses, for ever, or not at all; clock line held; a display write or clock transfer that never finishes; the longest ones are not given up; one screen fits into the time between redraws |
@@ section 3.3
-| CT-RTC | Clock task | Set, read, update once per second, read failure; errors have the right time and are logged |
+| CT-RTC | Clock task | Set, read, update once per second, read failure; errors have the right time and are logged; a bus on which no transfer finishes does not stop other tasks |
@@ section 7.2
 | RT-10 | Display holds its data line | ... |
+| RT-11 | Clock chip holds its data line | Over SWD, work the clock's pins by hand until the clock chip holds SDA low, then reset. The application starts and the time is right. With SDA held low while the application runs, the other tasks keep running, and the time comes back when it is let go |
@@ section 9, Bootloader
-| BOOT-11 | UT-BUS | RT-10 |
+| BOOT-11 | UT-BUS, CT-RTC | RT-10, RT-11 |
````
