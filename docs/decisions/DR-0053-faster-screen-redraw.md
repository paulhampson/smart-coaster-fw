# DR-0053: Run the display bus at 400 kHz, and do not drop redraws

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | DSP-18, new |
| **Related** | Issue [#83](https://github.com/paulhampson/smart-coaster-fw/issues/83). [DR-0030](DR-0030-start-without-the-display.md). Architecture, section 4. Verification plan, sections 3.2, 3.3, 7.1 and 9 |

## Context

The screen is slow to follow the encoder. Reading the code shows two causes.

1. **The bus is slow.** The application and the bootloader leave the display's I2C bus at the driver's default of 100 kHz.
   One redraw sends 1,161 bytes, which takes 112 ms. Storage, monitoring and application tasks
   wait during that time. The code allows 30 redraws a second, but the bus allows fewer than 10.
2. **Some redraws are dropped.** A redraw that falls due less than 33 ms after the last one is skipped, and nothing asks
   for it again. The change then waits for the next regular redraw, up to 200 ms later. Input that arrives while a frame is
   being sent is always handled just after it, so it is always hit by this.

The display controller, an SH1106, and the RP2040 both support 400 kHz.

### Measured on a coaster

On 2026-12-31, on the test coaster, with trial builds that were not kept. Each input time is the mean, and the range, of
24 encoder steps in the settings menu. A step counts as shown when the whole changed screen has been sent.

| | 100 kHz, now | 400 kHz | 400 kHz, and no dropped redraws |
|---|---|---|---|
| Sending one screen | 112 ms | 30 ms | 30 ms |
| Drawing one screen in memory | 15 ms, at most 22 ms | 15 ms, at most 22 ms | 15 ms, at most 23 ms |
| Single steps, from input to screen | 164 ms (134 to 208) | 97 ms (52 to 312) | 62 ms (52 to 73) |
| Quick steps, 70 ms after the last change | 194 ms (134 to 330) | 91 ms (52 to 269) | 104 ms (53 to 137) |
| Failed writes in 60 screens | 0 | 0 | 0 |

For quick steps, the second part shortens the longest wait but not the mean.

**Does the data arrive intact?** The RP2040 recorded its own bus lines, decoded them and compared them with what it had
sent. The times are at the RP2040's pins. The limits are those of the SH1106 datasheet, version 2.2, page 43, which gives
400 kHz as the fastest clock.

| | 100 kHz | 400 kHz | 500 kHz | Datasheet limit at 400 kHz |
|---|---|---|---|---|
| Bytes compared, bytes wrong | 1,990, 0 | 6,800, 0 | 6,800, 0 | |
| Clock low, shortest | 6.08 µs | 1.57 µs | 1.26 µs | 1.3 µs |
| Clock high, shortest | 4.42 µs | 1.15 µs | 0.93 µs | 0.6 µs |
| Data ready before the clock rises, shortest | 5.68 µs | 1.18 µs | 0.88 µs | 0.1 µs |

- The display acknowledged every write in 2,000 more screens at 400 kHz, sent one after another.
- Eight bytes read back from the display's memory were right at 400 and at 500 kHz. A read-back of whole rows did not work
  at any speed, 100 kHz included, so it shows nothing. The display seems to need a certain command first.
- **Not known:** how the picture looks to a person, because nobody has looked at the panel at 400 kHz. The shape of the
  signals was not measured either. That needs an oscilloscope.

## Decision

1. **400 kHz in both programs.** One constant in `display_bus`, in `smartcoaster-shared-utils`, gives the speed. The clock
   chip has its own bus, which stays at 100 kHz.
2. **Delay a redraw instead of dropping it.** If a redraw falls due less than 33 ms after the last one, the display task
   does it as soon as the 33 ms are over. Changes that arrive in between share that one redraw.

```mermaid
flowchart TD
    change["Input, new data or 200 ms tick"] --> soon{"Less than 33 ms since<br/>the last redraw?"}
    soon -- no --> draw["Redraw now"]
    soon -- "yes, today" --> drop["Skipped until the next<br/>event or tick"]
    soon -- "yes, new" --> wait["Wait for the rest of<br/>the 33 ms"] --> draw
```

The 50 ms limit on each write (DR-0030), the 200 ms tick and the 33 ms spacing do not change.

## User interface

None. Every screen, text and LED pattern stays the same. The screen only follows input sooner.

## Why this option

- Both parts are small, and each removes one of the two causes. A faster bus alone still leaves waits of up to 200 ms.
- 400 kHz is the highest speed that the display controller is made for.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No risk | The screen stays slow |
| Only the faster bus | Smallest change | Input that arrives during a redraw still waits for the next tick |
| Only stop dropping redraws | No electrical risk | Each redraw still blocks other tasks for more than 100 ms |
| Faster than 400 kHz | Shorter still | Outside what the display controller is made for |
| Do not send a screen, or parts of it, that did not change | Less bus traffic | A disturbed picture would no longer be repaired by the next redraw. Most of the gain comes without it. It can be a change of its own |
| Send the screen in the background | Other tasks would not wait | The display driver only has blocking calls. It would have to be replaced |

## Consequences

- Other low-priority tasks wait for a much shorter time during each redraw.
- While the encoder is turned quickly, there are more redraws than now, at most one for each 33 ms pause.
- The bootloader change reaches only coasters whose bootloader is written with a debug probe.
- Stored data, the update protocol and dependencies do not change.

## Benefits

- The screen follows the encoder and button sooner.
- The display task leaves more time for other tasks.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Weak pull-ups make the bus unreliable at 400 kHz | Unlikely on the test coaster, serious: a disturbed or frozen picture | Measured above, with no errors even at 500 kHz. The check is repeated with the final build |
| Other coasters have different display modules or wiring | Possible. Only one coaster is tested | A disturbed picture is repaired by the next redraw, within 200 ms. A failed write is logged and the coaster carries on |
| More redraws slow other tasks while the encoder is turned | Unlikely | The 33 ms pause between redraws stays |

## Verification

Written first, and seen to fail.

| Test | Requirement |
|---|---|
| **UT-BUS:** the bytes that the real display driver sends for one screen, at the chosen speed, fit into the 33 ms between redraws | DSP-18 |
| **CT-DSP:** an input just after a redraw is on the screen as soon as 33 ms have passed, not at the next tick. Several inputs in that time share one redraw | DSP-18 |

**On a coaster, through the bench,** with the final build of both programs: the time that one screen takes to send, and no
display errors in the log while the menu is used. The bench has no camera, so a person has to look at the panel.

**Not tested:** other display modules, and other temperatures.

## Changes to grounding documents

The UI specification does not change. It already says that the screen is redrawn after each input. Applied after approval.

````diff
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
+| DSP-18 | The screen shall show the effect of an input within 200 ms, unless a history read or flash write is in progress. | Implemented | `CORE/hmi/display.rs`, `display_bus.rs` in `smartcoaster-shared-utils` |
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ section 4, "Things to know"
-- **The display blocks its level.** The SH1106 driver uses blocking I2C and sends the whole 1024-byte frame each
-  time. At the default 100 kHz that is at least 92 ms (*calculated*). The code limits drawing to 30 frames per
-  second, but the bus allows only about 10. The other low-priority tasks wait during each frame.
+- **The display blocks its level.** The SH1106 driver uses blocking I2C and sends the whole 1024-byte frame each
+  time. The bus runs at 400 kHz, the most that the display is made for, so that takes about 30 ms (*measured*). The other
+  low-priority tasks wait during each frame. There are at least 33 ms between frames. A redraw that falls due sooner is
+  delayed until then, not dropped.
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ section 3.2, UT-BUS
-... the longest write is not given up |
+... the longest write is not given up; one screen fits into the time between redraws |
@@ section 3.3
+| CT-DSP | Display manager | An input just after a redraw is shown once 33 ms have passed; several share one redraw |
@@ section 7.1, HT-08
-... none lost at normal speed, no panic at any speed |
+... none lost at normal speed, no panic at any speed, and each step at normal speed is on the screen within 200 ms |
@@ section 9, Display
+| DSP-18 | UT-BUS, CT-DSP | HT-08 |
````
