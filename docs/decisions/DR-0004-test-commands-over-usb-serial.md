# DR-0004: Carry the test commands over USB serial instead of UART

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-29 |
| **Approved by** | *Waiting for the developer* |
| **Requirements** | SYS-09, SYS-10, SYS-11 |
| **Related** | [Verification plan](../VERIFICATION_PLAN.md), sections 4 to 6; DR-0001; OI-0002; proposed OI-0004 and OI-0005; NVM-10, NVM-11 |

## Context

The verification plan puts the debug and test command interface on UART0, through header H4. The developer asked for it to
use serial over USB instead. Nothing has been built yet, so only documents change now.

The coaster's USB socket is already connected to the rig for power and firmware updates. The bootloader already appears as
a USB serial device. The application does not use USB today.

## Decision

The test image provides the command interface as a USB serial device (CDC-ACM) on the coaster's USB-C socket. UART0 and
header H4 are no longer used. The command format and the commands stay the same.

```mermaid
flowchart LR
    ot["Test program"] -- "test commands,<br/>firmware update" --> usb["USB-C"]
    ot -- "flash, reset, log,<br/>display, inputs" --> probe["Debug probe"] --> swd["H5 SWD"]
    usb --> dut["Smart Coaster"]
    swd --> dut
```

- **Test image only.** The USB code is compiled only with the `test-cli` feature. The release application still does not
  start the USB peripheral, as SYS-11 needs.
- **Identity.** It uses the project's existing VID and PID, with the product name `SmartCoaster Test`. The test program
  uses the name to tell it from the bootloader.
- **Priority.** The USB device task and the command task both run in the high-priority executor. Some `embassy-usb` types
  may not be `Send`, which that executor needs from outside. If so, they are created in a task that already runs there.
- **Restarts.** The port disappears when the coaster restarts, so the test program must reconnect.

## Why this option

- One cable fewer, and no wiring to header H4.
- Any SWD probe that `probe-rs` supports will do. It does not need a serial port.
- USB holds data back while the coaster is busy, so characters are not lost during a flash erase.
- The bootloader already shows how to do it, with the same crate.
- One less path that could feed power to the coaster during power-cut tests. The SWD lines remain.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing: keep UART0 on H4 | Works from the first moments after a reset. The port stays open across restarts. Less code in the test image | Needs extra wiring and a probe with a serial port. Loses characters while interrupts are off |
| Offer both UART and USB | UART remains as a fallback | Two connections to build and test, for little gain |
| Send commands over SWD with RTT | No USB code in the test image | Shares the probe with the log, and is not a serial port, so it differs more from the simulated coaster |
| A separate PID for the test image | Clearer to tell apart | Needs another PID from pid.codes. The product name is enough |

## Consequences

- The test image gains a USB device that the release image does not have, so the two differ more than before.
- The test program must find the port by identity and reconnect after each restart.
- `embassy-usb` 0.5.1 becomes an optional dependency of the application when T7 is built. The bootloader already uses it,
  but it has not been reviewed. Its review will be written and approved with T7, before it is added.
- [ARCHITECTURE.md](../ARCHITECTURE.md) describes the code as it is now, so it changes when T7 is built.
- DR-0001 mentions UART in its context and diagram. Its decision still stands, so that record is not changed.

## Benefits

- Simpler rig, with a wider choice of debug probe
- No lost characters
- The same socket and cable as normal use

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Commands are unavailable during start-up, after a panic, or when the processor is halted | Certain, minor | Use SWD for the log, display and inputs at those times |
| USB activity changes timing, so the test image behaves differently from the release image | Possible, moderate | The release image is tested separately (RT tests) |
| A long flash erase or heavy load delays replies past 1 second | Possible, minor | Repeated requests are not carried out twice. Try it on a coaster in stage 4 (OI-0004) |
| The port does not return cleanly after a restart | Possible, moderate | Wait with a time limit and report a failure. Try it in stage 4 (OI-0004) |
| Commands or updates go to the wrong serial port | Possible, moderate | Match VID, PID and product name, and always pass `--port` to the update tool |
| Planned USB features (NVM-10, NVM-11) need the same USB connection | Likely, moderate | Tracked as OI-0005 |

## Verification

This change is to documents only, so no test is written first. The diagrams were checked to render.

When T7 is built, its tests come first: command format, repeated requests and the reset sequence against the simulated
coaster (L3), then the real USB connection on a coaster (L4). ST-4 checks that the release image has no test command code.

## Changes to grounding documents

The exact changes to the verification plan and requirements, and two new open items. They will be applied once approved.

```diff
diff --git a/docs/OPEN_ITEMS.md b/docs/OPEN_ITEMS.md
index 3678a9b..28b1516 100644
--- a/docs/OPEN_ITEMS.md
+++ b/docs/OPEN_ITEMS.md
@@ -12 +12,3 @@ IDs always increase and are never reused. Closed items stay in the table.
 | OI-0003 | Choose a USB hub that can switch off power for the test rig, and check that it really cuts power (verification plan, section 6). | Open | 2026-12-28 | | |
+| OI-0004 | The USB command interface has not been tried on a coaster. Check that it answers within 1 second during flash erases and heavy load, and that it reconnects after a reset (verification plan, section 4). | Open | 2026-12-29 | | |
+| OI-0005 | The planned USB features NVM-10 and NVM-11 will also need the application's USB connection. Decide how the test image offers both them and the test commands. | Open | 2026-12-29 | | |
diff --git a/docs/REQUIREMENTS.md b/docs/REQUIREMENTS.md
index 57abd45..23b1352 100644
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
@@ -185,4 +185,4 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 | SYS-08 | Consumption calculations shall have automated tests, run in CI. | Planned | Review. The only two tests in the repository are placeholders. |
-| SYS-09 | A test build shall provide a command interface over UART to operate the inputs, inject weights and faults, and read the device state. | Planned | [Verification plan](VERIFICATION_PLAN.md), section 4 |
-| SYS-10 | The image shown on the display shall be readable by automated tests, over UART in the test build and over SWD in any build. | Planned | [Verification plan](VERIFICATION_PLAN.md), section 5 |
+| SYS-09 | A test build shall provide a command interface over USB serial to operate the inputs, inject weights and faults, and read the device state. | Planned | [Verification plan](VERIFICATION_PLAN.md), section 4 |
+| SYS-10 | The image shown on the display shall be readable by automated tests, over USB serial in the test build and over SWD in any build. | Planned | [Verification plan](VERIFICATION_PLAN.md), section 5 |
 | SYS-11 | Release builds shall not include the test command interface. | Planned | [Verification plan](VERIFICATION_PLAN.md), section 4 |
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
index 7afe077..ef236b7 100644
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -6,4 +6,4 @@ How the firmware, host tools and web page are verified against [REQUIREMENTS.md]
 - **Off device:** four layers of automated tests that run in CI on every pull request.
-- **On target:** automated tests on a real coaster, connected by SWD, USB and UART. A person starts them, and they
-  produce a test report. A firmware release is published only if a CI check accepts that report.
+- **On target:** automated tests on a real coaster, connected by SWD and USB. A person starts them, and they produce a
+  test report. A firmware release is published only if a CI check accepts that report.
 - **Bugs** are tracked in GitHub issues, not here. Section 8.3 says how tests refer to them.
@@ -82,3 +82,3 @@ Three decisions shape the plan:
 | T6 | Add the display recorder (section 5). | Capture on both images |
-| T7 | Add the `test-cli` feature and UART task (section 4). | On-target control |
+| T7 | Add the `test-cli` feature, with a USB serial device and command task (section 4). | On-target control |
 
@@ -192,7 +192,13 @@ extra command, `sim advance <seconds>`, moves its clock.
 
-A text interface on UART0, compiled only with the `test-cli` feature.
-
-- **Connection:** header H4 on PCB revision 1. Pin 3 is the coaster's TX (GPIO0), pin 1 its RX (GPIO1) and pin 2 ground.
-  115200 baud, 8N1, 3.3 V. The firmware uses neither GPIO today.
-- **Runs in:** the high-priority executor, so it still answers when the display or storage task is busy or stuck.
+A text interface over USB serial, compiled only with the `test-cli` feature.
+
+- **Connection:** the coaster's USB-C socket. The test image appears as a USB serial device (CDC-ACM), using the same
+  `embassy-usb` crate as the bootloader. The baud rate setting has no effect.
+- **Identity:** the same VID and PID as the bootloader (`0x1209`, `0x4004`), with the product name `SmartCoaster Test`.
+  The host uses the product name to tell the two apart.
+- **Test image only:** the release application still does not start the USB peripheral.
+- **Runs in:** the high-priority executor, for both the USB device task and the command task, so it still answers when the
+  display or storage task is busy or stuck.
+- **Not available:** before the computer has recognised the USB device, after a panic, or while the debug probe has halted
+  the processor. Tests use SWD at those times.
 - **Never changes behaviour:** commands act on the coaster's inputs and read its state. They do not call application
@@ -220,4 +226,9 @@ a CRC-16 of the line.
 - If no final line arrives within 1 second, the host sends the same line again. The coaster repeats its stored reply to a
-  repeated sequence number and does not carry out the command twice. This matters because interrupts are off while flash
-  is erased, so received characters can be lost.
+  repeated sequence number and does not carry out the command twice. USB does not lose characters while interrupts are off
+  for a flash erase, but replies are delayed, and one can be lost if the connection drops.
+- The serial port disappears when the coaster restarts. For `reset`, the coaster sends its final line before restarting.
+  The host never repeats `reset`: it treats the port closing as success, waits for the port to return, with a time limit,
+  and starts a new sequence.
+- A reply whose length is an exact multiple of 64 bytes is followed by an empty USB packet, so that the host does not wait
+  for more.
 
@@ -262,5 +273,5 @@ flowchart LR
     rec --> mir["DISPLAY_MIRROR<br/>static, about 1 KB"]
-    mir -- "test image: display dump" --> uart["UART"]
+    mir -- "test image: display dump" --> usb["USB serial"]
     mir -- "either image: memory read" --> swd["SWD"]
-    uart --> png["PNG"]
+    usb --> png["PNG"]
     swd --> png
@@ -273,4 +284,4 @@ flowchart LR
   a frame only if the counter is even and the same before and after reading.
-- **Transfer:** `display dump` sends 16 lines of 64 bytes in hexadecimal, each with the usual CRC. A frame takes about
-  0.2 seconds at 115200 baud.
+- **Transfer:** `display dump` sends 16 lines of 64 bytes in hexadecimal, each with the usual CRC. That is about
+  2.4 KB. The time it takes over USB has not been measured.
 - **Same decoder everywhere:** L2, L3 and L4 all produce the same PNG format and can share reference images.
@@ -298,6 +309,5 @@ flowchart LR
     end
-    dbg["Debug probe<br/>SWD and UART"]
+    dbg["Debug probe<br/>SWD"]
     subgraph dut["Smart Coaster, PCB revision 1"]
         h5["H5 SWD"]
-        h4["H4 UART0"]
         usb["USB-C"]
@@ -305,5 +315,4 @@ flowchart LR
     prs --> dbg
-    ot -- "commands" --> dbg
+    ot -- "test commands" --> usb
     dbg --> h5
-    dbg --> h4
     ldr -- "firmware update" --> usb
@@ -315,7 +324,8 @@ flowchart LR
 | SWD (H5: 3 SWDIO, 2 ground, 1 SWCLK) | Flashing, reset, `defmt` log, reading `DISPLAY_MIRROR`, operating inputs on the release image |
-| UART (H4) | Test commands |
-| USB | Power, and firmware update in the bootloader |
+| USB | Power, test commands on the test image, and firmware update in the bootloader |
 
-- **Equipment:** one coaster with scale, display and LEDs fitted, used only for testing, and one probe that offers both
-  SWD and a serial port, such as the Raspberry Pi Debug Probe. No other wiring is needed.
+- **Equipment:** one coaster with scale, display and LEDs fitted, used only for testing, one SWD probe that
+  `probe-rs` supports, such as the Raspberry Pi Debug Probe, and a USB data cable. No other wiring is needed.
+- **Choosing the port:** the test program finds the coaster by VID, PID and product name, never by taking the first serial
+  port. It passes the bootloader's port to `firmware-loader-cli` with `--port`.
 - **Physical set-up:** keep the coaster still, with nothing on it. Tests that need a load inject it.
@@ -328,3 +338,3 @@ flowchart LR
   - Put both the coaster and the debug probe on switched ports and turn both off. A powered probe can feed the coaster
-    through its UART and SWD lines, so the coaster would not lose power fully.
+    through its SWD lines, so the coaster would not lose power fully.
   - Leave the battery header (H2) empty.
@@ -333,2 +343,3 @@ flowchart LR
     zero.
+  - The serial port disappears with the power. The test program reconnects to it, and to the probe, afterwards.
 
@@ -347,3 +358,3 @@ flowchart LR
   off-device tests, so there is no second copy to maintain.
-- **Two connections behind one trait.** `Coaster` works over UART to a real coaster, or over a pseudo-terminal to the
+- **Two connections behind one trait.** `Coaster` works over USB serial to a real coaster, or over a pseudo-terminal to the
   simulated one. The SIM tests in section 3.5 use it in CI.
@@ -455,3 +466,3 @@ not measurements.
 
-**The report** is `on-target-report.json`, with a zip of the evidence: JUnit file, `defmt` logs, UART transcript and all
+**The report** is `on-target-report.json`, with a zip of the evidence: JUnit file, `defmt` logs, command transcript and all
 screen captures. Both stay attached to the release. The JSON holds:
@@ -663,3 +674,3 @@ Each stage is useful by itself.
 | 3 | T5 and T6; golden images; simulated coaster with the command interface; XFR, CLI and WEB | All off-device layers in place |
-| 4 | T7; try the pad override and capture on a coaster; build the rig; HT-01 to HT-04 | First on-target results, started by hand |
+| 4 | T7; try the USB command interface, pad override and capture on a coaster; build the rig; HT-01 to HT-04 | First on-target results, started by hand |
 | 5 | Remaining HT and RT tests; the report | Full on-target suite, producing reports |
```
