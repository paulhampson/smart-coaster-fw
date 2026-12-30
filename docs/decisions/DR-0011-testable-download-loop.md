# DR-0011: Move the download loop to its own crate and test whole firmware transfers

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Requirements** | None changed. Tests cover BOOT-02 to BOOT-05 and BOOT-07 |
| **Related** | Verification plan, change T5 and tests XFR and UI-BOOT. Dependency review of [embassy-boot](../dependency-review/embassy-boot.md). Follows [DR-0010](DR-0010-display-recorder-and-golden-images.md). Bug [#30](https://github.com/paulhampson/smart-coaster-fw/issues/30) |

## Context

The loop that receives new firmware has no tests. It names the RP2040's USB types, so it does not build on a computer. A
fault in it could install a damaged image, or stop updates from working. The verification plan asks for the loop to accept
any byte stream, flash and status display (T5), and for transfer tests that join it to the real host session (XFR).

UI-BOOT, the other bootloader test in the plan, was completed by DR-0010 and already runs in CI.

What limits the choice:

- Coasters keep the bootloader they were made with, so the protocol must not change.
- No coaster is available for this work. The change must be small and easy to check by reading.

A trial of this change passed all the tests below. It also found two faults in today's loop, which this change does not
fix:

| Found in the trial | Effect |
|---|---|
| An image up to 4 KB larger than the 2 MB application area is accepted | The incoming partition is one 4 KB sector larger than the application's, so the image fits there. The end is then cut off when it is installed. Real images are about 210 KB |
| A host tool that is stopped and started again during a transfer waits for ever | The coaster ignores the new `Hello` until its power is turned off and on |

## Decision

Move the loop, unedited where possible, to a new crate, `smartcoaster-bootloader-core`, and test it there. The
bootloader's behaviour and the bytes on the wire stay the same.

```mermaid
flowchart LR
    subgraph core["smartcoaster-bootloader-core"]
        loop["firmware_download<br/>and message framing"]
    end
    subgraph coaster["On the coaster: smartcoaster-bootloader"]
        usb["USB serial"]
        fl["RP2040 flash"]
        disp["Display channel"]
    end
    subgraph test["In CI: XFR tests"]
        host["Real host session"]
        link["Link in memory,<br/>with faults"]
        ram["Flash in memory"]
        boot["Real embassy-boot<br/>start-up and swap"]
    end
    usb --- loop
    fl --- loop
    disp --- loop
    host --- link --- loop
    loop --- ram --- boot
```

**1. What moves.** `cbor_send_receive.rs`, and the `firmware_download` function with its states. The USB set-up, the
partitions, the button check and the display task stay in `smartcoaster-bootloader`.

**2. Edits to the moved code**

| Today | Becomes |
|---|---|
| USB `Sender` and `BufferedReceiver` | Any `Write` and `Read` from `embedded-io-async`. The USB types already implement them, and the code already calls only these |
| `BlockingFirmwareUpdater` from `embassy-boot-rp` | The same type, named through `embassy-boot`. It already accepts any `NorFlash` |
| `status_publisher.publish_immediate(…)` | `show_status(…)`, a closure that makes the same call |
| `defmt` log macros | The same macros on the coaster, and the `log` crate on a computer. Module names in the debug log change |
| Chunk count for the display, rounded up by hand | `div_ceil`, because `clippy` reports the old form. Same result for any image that fits |

**3. XFR tests** join the loop to the real `SmartcoasterHostFirmwareLoader`. After each transfer, the real `embassy-boot`
start-up code runs on the flash in memory, and the test checks which firmware would start. The test link can change, drop
or repeat any message. A panic in the loop counts as a reset, as on the coaster.

**4. CI.** XFR runs in the existing `unit and component` job, not in the planned `system` job. The tests take under a
second, and the `system` job does not exist yet.

**5. The bootloader's lint list** loses `manual_div_ceil` (OI-0006). The new crate allows no lints.

## Why this option

- The code that decides what gets installed is tested as it is, with the real updater and the real host session.
- The compiler checks that the USB connection still fits. No adapter code is added to the bootloader.
- Git shows the framing as a rename, and the loop differs in only a few lines.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No risk from the move | The most critical code stays untested, and later fixes to it could not be tested either |
| Put the loop in `smartcoaster-core` | No new crate | The bootloader would depend on all the application's code and crates |
| Put the loop in `smartcoaster-messages` | No new crate | The host tools and web page would depend on flash and bootloader crates |
| Make the bootloader crate itself build on a computer | Nothing moves | Needs conditional compilation throughout, around the RP2040 crates |
| Fix the two faults at the same time | Fewer steps | They change what the bootloader does. Each needs its own decision, and tests like these first |
| Add the `system` CI job now | Matches the plan as written | A second job would build the same crates again, for tests that take under a second |

## Consequences

- Changes to the update protocol or the loop are tested against the host session on every pull request.
- The bootloader binary is not identical. In the trial, flash went from 56,360 to 58,024 bytes, of 65,280. RAM stayed at
  13,052 bytes. Almost all the growth is a different compiler choice about inlining the screen text code, not the loop.
- Coasters in use are not affected, because an update over USB does not replace the bootloader.
- No change to stored data, the host tools, the protocol or anything the user sees.

## Benefits

- Damaged, lost, repeated and out-of-order chunks, wrong hashes and broken links are checked without a coaster.
- The simulated bootloader that the CLI and WEB tests need can use the same crate.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The new bootloader has a fault that tests on a computer cannot show, such as in USB, timing or stack use | Unlikely, serious for coasters made with it | Keep the edits to those listed. OI-0011 says to try an update on a coaster before a bootloader is released |
| The protocol changes by accident | Very unlikely, serious | A test fixes every byte the coaster sends in a whole session |
| The link in memory differs from USB | Certain, minor | It moves at most 64 bytes at a time, as USB does. RT-04 to RT-06 cover real USB |
| `embassy-boot` and `embassy-boot-rp` get different versions | Possible, minor | The bootloader does not compile |

## Verification

The tests are written in the new crate first, and fail because the loop is not there. Once the loop has moved, single
faults are put into it on purpose, to check that the tests notice. All tests describe today's behaviour.

| Tests | Requirements |
|---|---|
| Images of 1 byte, one chunk less a byte, exactly one chunk, one byte over, one flash sector, one byte over that, and the largest that fits. The new firmware starts | BOOT-03, BOOT-05 |
| Every byte the coaster sends in a session | BOOT-07 |
| Status messages after each chunk and on installing | BOOT-02 |
| A damaged chunk is asked for again, twice if needed | BOOT-04 |
| A lost chunk stops the transfer, and the old firmware starts | BOOT-05 |
| Repeated and out-of-order chunks. The right firmware starts | BOOT-04 |
| Wrong hash: refused, incoming partition erased, old firmware starts | BOOT-05 |
| Image too large for the incoming partition: the loop panics, old firmware starts | BOOT-05 |
| Link lost at each message in turn. A working firmware starts, and a second try succeeds | BOOT-05 |
| Property test: random bit errors in messages to the coaster never install a wrong image and never cause a panic | BOOT-04, BOOT-05 |

- Random errors in messages *to the host* are left out, because they reach the known panic in #30.
- If the developer agrees to an issue for the 4 KB fault, a test for it is added and marked as an expected failure.
- Both firmware images are built, and all static checks run.
- **Not tested:** nothing is run on a coaster. That includes USB set-up, real flash, the display during a transfer, stack
  use, and released host tools with this bootloader.

## Changes to grounding documents

No requirement text or status changes. One new open item, OI-0011: the bootloader with the moved download loop has not
been run on a coaster. Applied after approval.

```diff
diff --git a/AGENTS.md b/AGENTS.md
--- a/AGENTS.md
+++ b/AGENTS.md
@@ -1 +1 @@ Working in the code
-| Test a crate that runs on a computer | `cargo test -p smartcoaster-core` (also `smartcoaster-messages`, `smartcoaster-host-core`, `smartcoaster-shared-utils`, `smartcoaster-test-macros`) |
+| Test a crate that runs on a computer | `cargo test -p smartcoaster-core` (also `smartcoaster-bootloader-core`, `smartcoaster-messages`, `smartcoaster-host-core`, `smartcoaster-shared-utils`, `smartcoaster-test-macros`) |
diff --git a/docs/ARCHITECTURE.md b/docs/ARCHITECTURE.md
index a034aaf..2361bbf 100644
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ -119,2 +119,3 @@ flowchart TD
         appcore["smartcoaster-core<br/>application logic with no hardware types"]
+        blcore["smartcoaster-bootloader-core<br/>firmware download loop"]
         msgs["smartcoaster-messages<br/>update protocol"]
@@ -134,4 +135,6 @@ flowchart TD
     appcore --> menu
+    bl --> blcore
     bl --> utils
-    bl --> msgs
+    blcore --> utils
+    blcore --> msgs
     core --> msgs
@@ -150,2 +153,5 @@ the pin assignments, the flash layout, and the few lines that connect each RP204

+`smartcoaster-bootloader-core` holds the loop that receives new firmware, for the same reason. It works with any byte
+stream and any flash. `smartcoaster-bootloader` gives it the USB connection, the flash partitions and the display.
+
 ### 3.2 Application modules
@@ -983,3 +989,3 @@ flowchart TD
         st["static<br/>format, lint, dependencies"]
-        ut["unit and component<br/>unit tests, screen images"]
+        ut["unit and component<br/>unit tests, screen images,<br/>firmware transfers"]
         fw["build<br/>bootloader, application, size check"]
@@ -1018,5 +1024,5 @@ The application records its version, git commit and tag at build time with the `
 - **Testing:** CI runs unit tests for `smartcoaster-core`, the messages, the host session and the shared drawing helpers.
-  It also compares every screen, including those of the bootloader, with a reference image. The application and
-  bootloader crates have no automated tests yet. [VERIFICATION_PLAN.md](VERIFICATION_PLAN.md)
-  describes the full plan.
+  It also compares every screen, including those of the bootloader, with a reference image, and runs whole firmware
+  transfers between the bootloader's download loop and the host session. The application and bootloader crates have no
+  automated tests of their own yet. [VERIFICATION_PLAN.md](VERIFICATION_PLAN.md) describes the full plan.

@@ -1058,3 +1064,4 @@ The application records its version, git commit and tag at build time with the `
 1. Change the types in `smartcoaster-messages`. Add new variants and fields with new numbers.
-2. Update both `BL/usb/firmware_downloader.rs` and `smartcoaster-host-core`.
+2. Update both `firmware_download.rs` in `smartcoaster-bootloader-core` and `smartcoaster-host-core`, and the transfer
+   tests that join them.
 3. Remember that coasters keep their old bootloader. Updates over USB replace only the application, so host tools must
diff --git a/docs/REQUIREMENTS.md b/docs/REQUIREMENTS.md
index dceff1a..a184bdb 100644
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
@@ -155,5 +155,5 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 | BOOT-02 | The display shall show update progress: hold prompt, waiting, chunks transferred, installing. | Implemented | `BL/display.rs`, `bootloader_screens.rs` in `smartcoaster-shared-utils` |
-| BOOT-03 | In update mode the device shall appear as a USB serial device and accept firmware over it. | Implemented | `BL/usb/firmware_downloader.rs` |
-| BOOT-04 | Each 256-byte chunk shall be checked with a CRC32 and requested again if it is wrong. | Implemented | `firmware_downloader.rs` |
-| BOOT-05 | The whole image shall be checked with Ascon-Hash256 before it is installed; on a mismatch the existing firmware shall be kept. | Implemented | `firmware_downloader.rs` |
+| BOOT-03 | In update mode the device shall appear as a USB serial device and accept firmware over it. | Implemented | `BL/usb/firmware_downloader.rs`, `firmware_download.rs` in `smartcoaster-bootloader-core` |
+| BOOT-04 | Each 256-byte chunk shall be checked with a CRC32 and requested again if it is wrong. | Implemented | `firmware_download.rs` |
+| BOOT-05 | The whole image shall be checked with Ascon-Hash256 before it is installed; on a mismatch the existing firmware shall be kept. | Implemented | `firmware_download.rs` |
 | BOOT-06 | If new firmware does not confirm that it started, the next boot shall restore the previous version. | Implemented | `embassy-boot`; `main.rs` calls `mark_booted` |
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
index 4327977..0e0c344 100644
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -69,6 +69,7 @@ Three decisions shape the plan:
   ST-6. The `unit and component` job runs UT-MSG, UT-HOST and UT-UTIL, and parts of UT-WGH, UT-SET, UT-LOG, CT-HMI,
-  CT-RTC, CT-LED, CT-STO and CT-MON. It also compares every screen in section 3.4 with its reference image.
-- T1 to T3 and T6 (section 2) are done. All the application logic is in `smartcoaster-core`.
-- `smartcoaster-core`, `smartcoaster-messages`, `smartcoaster-host-core` and `smartcoaster-shared-utils` build and run
-  tests on a computer. The application and bootloader crates do not, because they depend on `embassy-rp`.
+  CT-RTC, CT-LED, CT-STO and CT-MON. It also compares every screen in section 3.4 with its reference image, and runs XFR.
+- T1 to T3, T5 and T6 (section 2) are done. All the application logic is in `smartcoaster-core`, and the bootloader's
+  download loop is in `smartcoaster-bootloader-core`.
+- Those two crates, `smartcoaster-messages`, `smartcoaster-host-core` and `smartcoaster-shared-utils` build and run tests
+  on a computer. The application and bootloader crates do not, because they depend on `embassy-rp`.

@@ -457,4 +458,4 @@ flowchart LR
 | `static` | ST-1, ST-4 to ST-6 | Every pull request, push to `main` and tag | 5 min |
-| `unit and component` | UT, CT, UI | Same | 5 min |
-| `system` | SIM, XFR, CLI | Same | 10 min |
+| `unit and component` | UT, CT, UI, XFR | Same | 5 min |
+| `system` | SIM, CLI | Same | 10 min |
 | `web` | WEB | Same | 5 min |
```
