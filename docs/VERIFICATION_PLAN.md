# Smart Coaster Verification Plan

How the firmware, host tools and web page are verified against [REQUIREMENTS.md](REQUIREMENTS.md).

- **Status:** partly built. The off-device layers run in CI. The test image and the on-target test program are built too,
  with the on-target tests HT-01 to HT-07, HT-09 to HT-12, HT-17 and RT-01 to RT-09. The other on-target tests, the
  report and the release gate are not built yet.
- **Off device:** four layers of automated tests that run in CI on every pull request.
- **On target:** automated tests on a real coaster, connected by SWD and USB. A person starts them, and they produce a
  test report. A firmware release is published only if a CI check accepts that report.
- **Bugs** are tracked in GitHub issues, not here. Section 8.3 says how tests refer to them.

## Contents

1. [Approach](#1-approach)
2. [Changes needed to make the firmware testable](#2-changes-needed-to-make-the-firmware-testable)
3. [Off-device tests](#3-off-device-tests)
4. [Test command interface](#4-test-command-interface)
5. [Display capture](#5-display-capture)
6. [On-target test rig](#6-on-target-test-rig)
7. [On-target tests](#7-on-target-tests)
8. [CI and the release gate](#8-ci-and-the-release-gate)
9. [Requirement coverage](#9-requirement-coverage)
10. [What automation does not cover](#10-what-automation-does-not-cover)
11. [Delivery order](#11-delivery-order)

## 1. Approach

| Layer | What it proves | Runs on | When |
|---|---|---|---|
| L0 Static | The code is formatted, lint-free, builds for every target and fits in memory | CI | Every pull request and push to `main` |
| L1 Unit | One function or type gives the right answer | CI | Same |
| L2 Component | One task behaves correctly over time with its neighbours faked; every screen looks right | CI | Same |
| L3 System | The whole application, the update protocol, the command-line tool and the web page work together | CI | Same |
| L4 On target | The real binaries work on the real board | Rig, started by hand | Before each firmware release, and whenever useful |

A test belongs in the lowest layer that can prove the point. L4 is for what only hardware can show: drivers, timing,
flash, interrupts, memory and the bootloader. It is not a second copy of L2.

```mermaid
flowchart TB
    subgraph ci["CI, no hardware"]
        L0["L0 Static<br/>format, lint, build, size"]
        L1["L1 Unit<br/>calculations, encoding, framing"]
        L2["L2 Component<br/>one task, virtual clock, golden images"]
        L3["L3 System<br/>simulated coaster, update protocol, tools"]
        L0 --> L1 --> L2 --> L3
    end
    subgraph rig["Rig, real coaster"]
        HT["L4 test image<br/>full suite through the command interface"]
        RT["L4 release image<br/>shorter suite on the exact files to be released"]
        HT --> RT
    end
    L3 -- "draft release" --> HT
    RT -- "test report" --> gate["Release gate in CI"]
    gate -- "accepted" --> rel["Published release"]
```

Three decisions shape the plan:

1. **One command interface, two devices.** The simulated coaster in L3 and the real coaster in L4 accept the same
   commands, so system tests can run on both. A test is developed in CI and then reused on the rig.
2. **Two images on target.** Commands that inject weights should not be in a released product, so they are compiled only
   into a test image. The release image is then tested separately, using only SWD and USB.
3. **Time is controlled.** Much of the behaviour depends on minutes, hours and midnight. Off device, tests use a virtual
   clock. On target, tests set the real-time clock close to the moment of interest.

### Starting point

- CI builds the bootloader, application, test image, command-line tool and web page, and runs all the L0 static checks.
  The `unit and component` job runs all the unit tests (section 3.2) and component tests (section 3.3). It also
  compares every screen in section 3.4 with its reference image, and runs XFR. The `system` job runs SIM and CLI, and the
  `web` job runs WEB.
- T1 to T7 (section 2) are done. All the application logic is in `smartcoaster-core`, and the bootloader's download loop
  is in `smartcoaster-bootloader-core`.
- Those two crates, `smartcoaster-messages`, `smartcoaster-host-core` and `smartcoaster-shared-utils` build and run tests
  on a computer. The application and bootloader crates do not, because they depend on `embassy-rp`.

## 2. Changes needed to make the firmware testable

| ID | Change | Why |
|---|---|---|
| T1 | Move hardware-independent application code into a new library crate, `smartcoaster-core`. The application crate keeps `main.rs`, pin assignments and drivers. | Lets the code run on a computer |
| T2 | Replace the remaining hardware types in that code with traits (table below). | Same |
| T3 | Put `defmt` behind a small logging layer that uses `log` on a computer. | `defmt` needs a target-side logger to link |
| T4 | Split the drink monitor's calculations (rates, targets, hours left, daily reset) from its message handling, as plain functions. | Needed for SYS-08; unit tests need no tasks or channels |
| T5 | Make the bootloader's download loop generic over a byte stream, a flash device and a status sink. | It is tied to `embassy-usb` types today |
| T6 | Add the display recorder (section 5). | Capture on both images |
| T7 | Add the `test-cli` feature, with a USB serial device and command task (section 4). | On-target control |

Hardware types that T2 replaced:

| Before | Used by | Replaced with |
|---|---|---|
| `embassy_rp::gpio::Input` | `Debouncer`, rotary encoder | `embedded-hal` `InputPin` and `embedded-hal-async` `Wait`, as the HX711 driver already does |
| `Ds323x` on `I2C1` | `RtcControl` | The `DateTimeAccess` trait of the `ds323x` crate: get and set date and time |
| `embassy_rp::flash::Flash` | Storage manager type aliases, settings and log stores | A type parameter. `StorageManagerSequentialStorage` was already generic over `NorFlash` |
| `PioWs2812` | `LedController` | `LedOutput`, a trait with `write(&[RGB8; N])` |
| `sh1106` over I2C | `DisplayManager` | Nothing. It was already generic over `DisplayInterface` |

`AsyncStrainGaugeInterface`, `WeighingSystem` and `SettingsAccessor` already exist as traits, so weights, calibration and
settings can be faked without further change.

**Rules for tests:**

- **Virtual clock:** use the `mock-driver` feature of `embassy-time`. A quick trial ran an hour of a repeating
  60-second timer in about 2 ms. It uses a different timer queue from the coaster's. A test that needs the coaster's own
  goes in `smartcoaster-timer-tests`, which has its own fake clock and is tested with a command of its own.
- **Clean start for each test:** the application's channels and stores are `static`. A test program in `tests/` that uses
  them holds one test, because `cargo test` starts a process for each program. It may hold more if every test in it first
  empties the stores and channels it uses, and the tests take turns.
- **Flash model:** a RAM-backed `NorFlash` with the real page and sector sizes. It rejects writes to flash that has not
  been erased, and can fail or stop part-way through an operation on demand.
- **No sleeps:** a test waits for a condition with a time limit, never for a fixed delay.

## 3. Off-device tests

### 3.1 L0: static checks

| ID | Check | Fails when |
|---|---|---|
| ST-1 | `cargo fmt --check` and `cargo clippy` for host and `thumbv6m-none-eabi` | Any difference, or any warning not in the crate's list of allowed existing findings (`[lints.clippy]` in its `Cargo.toml`) |
| ST-2 | Build bootloader, application (release and `test-cli`), command-line tool on three systems, and WASM | A build fails, or the `.bin` file of the application or bootloader does not hold its version |
| ST-7 | Versions: `cargo xtask check-version` | A version has the wrong form, one is used again after its release or after the part changed, or a release tag and the package version differ |
| ST-3 | Section sizes from the ELF files | Bootloader exceeds 64 KB less 256 bytes, application exceeds 2 MB, or static RAM grows more than 10% without the baseline being updated. The test image is not measured, but does not link if it exceeds 2 MB |
| ST-4 | The release bootloader and application contain no test command code | The text `test_cli` is anywhere in the ELF file, which holds the names of all modules, also of code that was merged into other functions. It also fails if the names were removed from the file, or if the test image does not have the text, because the check would then prove nothing |
| ST-5 | `cargo deny` | A dependency has a known vulnerability, an incompatible licence, or comes from an unapproved source. Unsound, unmaintained and yanked dependencies are reported but do not fail |
| ST-6 | Requirement coverage: `cargo xtask coverage` | An Implemented or Partial requirement has no test, or the tables in section 9 are wrong |

For reference, release v2026.1.0 uses about 209 KB of flash and 32 KB of static RAM for the application, including its
16 KB heap, and 56 KB of flash for the bootloader. There is ample room for the test interface.

### 3.2 L1: unit tests

| ID | Subject | Main cases |
|---|---|---|
| UT-CALC | Consumption calculations | Day average with less than 1 hour elapsed; last-hour sum at the edges of the window; hours left at, before and after the target time; target already met; daily reset across midnight, month and year ends; targets of 0 and the maximum |
| UT-WGH | Weight conversion and calibration | Counts to grams; noise bits discarded; no noise and very large noise; false readings; negative loads; sign extension at 24 bits; calibration with no mass placed; a calibration that is not completed; stored values that cannot be used |
| UT-SET | Settings values | Round trip of every setting; every option in the menu converts to the value used; unset and corrupt values give the default in section 6.2 of the architecture document |
| UT-LOG | Log records | Encode and decode; records from older firmware still decode; corrupt data gives an error, not a panic |
| UT-MSG | USB messages | Round trip of every message; CRC and framing errors; split and joined frames; property tests with random bytes, which must never panic |
| UT-HOST | Host update session | Every state with expected, unexpected and out-of-range messages; a rejected image is reported as a failure |
| UT-UTIL | Shared drawing helpers | Text fitting and alignment |
| UT-ERR | Error log | The same error within an hour and after it; count; order; more than 100 entries; clear; times before the clock is read; unknown ends after a restart; unknown kinds of error; how often an entry is stored |
| UT-BUS | Display and clock bus protection | Data line held for 1 to 9 clock pulses, for ever, or not at all; clock line held; a display write or clock transfer that never finishes; the longest ones are not given up; one screen fits into the time between redraws |

UT-CALC, UT-MSG, UT-HOST and UT-UTIL also use property tests (`proptest`), such as "the total never decreases within a
day" and "decoding an encoded message gives the original". CI uses a fixed seed, so that a pull request cannot fail on a
random case that has nothing to do with it. Runs on a developer's computer use a new seed each time.

### 3.3 L2: component tests

Each test runs one real task with fake neighbours and the virtual clock.

| ID | Component | Main cases |
|---|---|---|
| CT-MON | Drink monitor | Place, lift, drink, refill; changes just under and over 10 g; unstable readings; messages read while the weight is unsteady, also from the start; many settings changed while the weight is unsteady; a vessel moved while messages arrive; the scale failing at start-up, while a weight settles, at rest and during a whole drink; totals and last-hour figure restored after a restart, also with damaged entries in the log; midnight while the vessel is on or off, and a drink just after it; target changes while running, also while the log is cleared; every message it sends is also drained slowly, to show that a slow reader cannot stop it |
| CT-WGH | Weighing manager, scale and HX711 driver | Reading rate; tare and calibrate; bit-level protocol against a scripted pin; read error, then recovery; scale that stops answering, or answers late; a request just after an error; errors and their ends are logged |
| CT-STO | Settings, history and error log storage | Survive a restart; log wraps and drops the oldest, and the whole day's total is still restored; entries moved from the former log; many settings changed while the log is cleared or entries are moved; 60-second read with a full log; new entries read while the log is cleared; power lost at every flash operation in turn, after which data must still be readable; power lost during a clear, which the next start finishes; errors kept, cleared and read again, also when the power is lost or the area is damaged; settings and history at the same addresses as before the error log; writes and reads that fail, and a display that fails, are logged; what is waiting is written before update mode starts |
| CT-APP | Application state machine | Every transition in the architecture document; every input in every state; 30 minutes in settings with monitoring still running; quick layout changes while the storage task is busy; input while old log entries are moved; a calibration that fails is logged; the error log is cleared only from the screen that asks first; update mode is started only from the screen that asks first; input in every state while the display is off |
| CT-LED | LED manager and controller | Pattern for each state, and for a scale error while monitoring; colour at each threshold, and as soon as the monitoring screen opens; brightness; smooth fades at low brightness; 240 frames per second |
| CT-HMI | Debouncer and encoder | Clean and bouncing edges; spikes and part steps; both directions; turning at up to 200 steps per second; long press; button held at start-up; button and encoder used together |
| CT-RTC | Clock task | Set, read, update once per second, read failure; errors have the right time and are logged; a bus on which no transfer finishes does not stop other tasks |
| CT-DSP | Display manager and changed rows | An input just after a redraw is shown once 33 ms have passed; several share one redraw; redraws go on after input at any time, with the coaster's executor and timer queue; only changed rows and one more are sent; a disturbed row and a failed write are repaired; it says when the display turns off and on |

### 3.4 L2: golden screen images

| ID | Subject |
|---|---|
| UI-MON | The five monitoring layouts, with typical, zero, maximum and over-target values, and the diagnostic layout, which cannot be selected |
| UI-MENU | Every settings menu page, highlighted item and option |
| UI-SET | Number, time, date, confirmation, calibration, test mode, About, heap, error and error log screens |
| UI-BOOT | Every bootloader screen |

- The real screen code draws into the display recorder, and the result is compared with a stored PNG. Every pixel must
  match. A missing image, or one that no screen uses, is a failure.
- Application screens are reached through the real `DisplayManager`, with the messages it gets on the coaster.
- Reference images record what the firmware does today, bugs included. If a screen has an open bug, another test checks
  the correct behaviour and is marked as an expected failure (section 8.3). A fix therefore removes the mark and changes
  the image.
- A failure uploads the expected image, the actual image and a highlighted difference.
- Reference images change only through `cargo xtask update-golden`, so every visual change appears in the pull request.
- Date, version and commit are fixed values in these tests.
- [UI_SPECIFICATION.md](UI_SPECIFICATION.md) can use the same images, so its screenshots stay up to date.

### 3.5 L3: system tests

**Simulated coaster.** `smartcoaster-sim` is a computer program that runs every application task from `smartcoaster-core`
with fake drivers. It offers the section 4 command interface on a pseudo-terminal, which looks like a serial port. An
extra command, `sim advance <seconds>`, moves its clock.

- **Time stands still between commands.** The clock moves only during `sim advance`, and in commands that take time, such
  as `btn click`. A test therefore gives the same result on a fast or a slow computer.
- **Optimised build:** it is built with the `sim` profile, which is quick to run. As in a release, numbers that overflow
  wrap round.
- **Restart:** `reset` starts the program again. Only the flash and the clock chip keep their contents.

| ID | Scenario |
|---|---|
| SIM-DAY | A full day: about 12 drinks and 3 refills, checking totals, rates, targets, log and screens each hour, then midnight; a restart in the evening |
| SIM-SET | Change every setting through the menu, restart, and check each is kept and used; take a drink with the settings or Test Mode open; leave the settings while the weight is unsteady; start update mode through the menu, also just after the first start; wake the display with each input, on each kind of screen |
| SIM-CAL | Calibrate through the screens, then check a known mass; leave out the mass, and press the button too early |
| SIM-ERR | Scale and clock faults while monitoring, in settings and while calibrating; input must keep working. After a failed calibration it stops until a restart, until WGH-06 is built. The faults are read from the error log after a restart, then cleared through the menu |
| SIM-SOAK | At least 30 simulated days of random but repeatable input, with long visits to the settings, shared between four coasters that run side by side; no panic, no stall, no heap growth |
| SIM-CLI | Every command in section 4.2; damaged, repeated and wrong requests |
| SIM-OT | The on-target test program (section 6.1) with a simulated coaster: every HT test, RT-01 and RT-02 pass, and an error message or a panic fails a test |

**Firmware update and tools.** `smartcoaster-bootloader-sim` is a coaster in update mode: the real download loop, updater
and start-up swap, with its flash in memory. After each transfer, the tests check which firmware it would start.

| ID | Subject | Main cases |
|---|---|---|
| XFR | Real download loop and real host session joined by an in-memory link | Complete transfer; corrupt, lost, repeated and out-of-order chunks; wrong hash; image of exactly one chunk, one byte over, and too large; link lost at each stage; host stopped at each byte, then a new session; released host session and released download loop, each with the new other side; new firmware that does not confirm that it started. Also the button check at power-on, on a fake pin, with a screen that takes time to draw. Also update mode that the application asks for, which the next start leaves |
| CLI | `firmware-loader-cli` against a simulated bootloader on a pseudo-terminal | Success; progress; rejection gives an error and non-zero exit code; unplugged part-way; coaster that does not answer; coaster with a newer protocol; file too large; no port found; options |
| WEB | Web page in headless Chromium (Playwright) with a fake Web Serial port joined to the simulated bootloader | Latest release and local file; progress; rejection; unplugged part-way; reloaded part-way; coaster that does not answer; coaster with a newer protocol; file too large; version display |

## 4. Test command interface

A text interface over USB serial, compiled only with the `test-cli` feature.

- **Connection:** the coaster's USB-C socket. The test image appears as a USB serial device (CDC-ACM), using the same
  `embassy-usb` crate as the bootloader. The baud rate setting has no effect.
- **Identity:** the same VID and PID as the bootloader (`0x1209`, `0x4004`), with the product name `SmartCoaster Test`.
  The host uses the product name to tell the two apart.
- **Test image only:** the release application still does not start the USB peripheral.
- **Building it:** `cargo xtask build test-image`. It is the application with the feature `test-cli`, in a build profile of
  its own, `test-image`. The profile has the same settings as a release but its own folder, so one image cannot take the
  place of the other.
- **Runs in:** the high-priority executor, for both the USB device task and the command task, so it still answers when the
  display or storage task is busy or stuck. If the storage does not answer within 0.5 s, `status` gives `layout=-`.
  Commands that read or write settings or the history have to wait for the storage.
- **Nobody reading:** if the computer does not collect a packet within 0.5 s, the coaster drops the rest of that reply. It
  is then ready for the next request.
- **With other USB features:** a feature that needs USB in the application (NVM-10, NVM-11) adds its own serial port or
  other interface to the same USB device. In the test image, the port for test commands comes last, so that a feature has
  the same interface numbers in both images. The test program takes the last serial port of the device called
  `SmartCoaster Test`. Until such a feature exists, it is the only one.
- **Not available:** before the computer has recognised the USB device, after a panic, or while the debug probe has halted
  the processor. Tests use SWD at those times.
- **Never changes behaviour:** commands act on the coaster's inputs and read its state. They do not call application
  logic directly.

### 4.1 Format

A request is `<sequence> <command>`. A reply is any number of data lines, then one final line. Each reply line ends with
a CRC-16 of the line, up to the space before the `*`. It is CRC-16/IBM-3740, in four hexadecimal digits.

```text
> 17 weight set 412.5
< 17 ok *3F2A
> 18 status
< 18 : state=Monitoring substate=VesselPlaced layout=1 *91C4
< 18 : total=250.0 last-hour=125.0 day-rate=17.9 *5E02
< 18 : mode=daily target=2000.0 target-rate=150.0 *A3D7
< 18 ok *77B0
> 19 weight set abc
< 19 err bad-argument *0D11
```

*The CRC values are examples.*

- Requests are at most 128 characters and reply lines at most 160. The host waits for the
  final line before sending the next request.
- If nothing arrives for 1 second, the host sends the same line again. Commands that read or write the
  history can take longer, so on a real coaster the host waits up to 60 seconds for those. If the same request
  arrives twice, the coaster repeats the final line and does not carry out the command again. A command that only reads
  is carried out again, because its reply can be too long to store. USB does not lose characters while interrupts are off
  for a flash erase, but replies are delayed, and one can be lost if the connection drops.
- The test image forgets the last request, and any unfinished one, when a program opens or closes the port. The next
  program can therefore use the same sequence numbers. A host must not send a request again after it has opened the port
  again, because the coaster could carry it out twice. It starts a new sequence. The simulated coaster cannot see its port
  open or close, so there a program starts with a command that only reads, such as `version`.
- The serial port disappears when the coaster restarts. For `reset`, the coaster sends its final line, takes itself
  off the USB bus and then restarts. Restarting the processor alone does not take it off the bus. After a reset by the
  debug probe, the port therefore stays until the application starts again, but does not answer.
  The host never repeats `reset`: it treats the port closing as success, waits for the port to return, with a time limit,
  and starts a new sequence.
- A reply whose length is an exact multiple of 64 bytes is followed by an empty USB packet, so that the host does not wait
  for more.

### 4.2 Commands

| Command | Action |
|---|---|
| `version` | Versions of the application, package and bootloader, commit, build type, PCB revision |
| `status` | Application state, monitoring state, total, rates, targets, active layout |
| `btn press\|release\|click\|hold <ms>` | Drive the button input. A click lasts 50 ms |
| `enc <n> [speed]` | Turn the encoder `n` steps; negative is anticlockwise. The speed is 1 to 50 steps per second, or 10 if left out |
| `weight real\|set <grams>\|raw <counts>\|noise <counts>` | Use the real scale, or replace its raw readings |
| `weight readings <n>` | The last readings that the scale's driver gave, at most 32, with a number above `n`. For each: its number, the time since start-up, the raw reading or `error`, and how long the clock line was high at most. A replaced weight does not change them |
| `fault scale\|rtc on\|off` | Make the scale or clock driver return errors |
| `rtc get\|set <ISO date-time>` | Read or set the clock chip |
| `setting get\|set <name> [value]` | Read or write a stored setting: `led-brightness`, `display-brightness`, `display-timeout`, `layout`, `empty-limit`, `target-type`, `target-daily`, `target-hourly`, `target-time`, `tare`, `gradient` or `noise-bits` |
| `log count\|dump <n>\|clear` | Inspect or clear the consumption history. On a real coaster with a full history, `count` holds up the other tasks for about 3 s, which shows as a scale error. `dump` does not, if `n` is more than the history can hold. The executor of the storage task does the clearing, so the display goes on |
| `errors` | List the entries of the error log, the newest first |
| `log fill <n> [ISO date-time]` | Write `n` generated records without a drink, one minute apart. The last one has this time, or the present time if it is left out. The executor of the storage task writes them, so the scale, LEDs and input go on |
| `display info` | Frame number, display on or off, contrast |
| `display dump` | Send the current frame (section 5) |
| `led get` | The last 12 colours sent to the LEDs |
| `tasks` | Time since each task last ran, and messages waiting in each channel |
| `mem` | Heap used, peak and size, and stack peak and size. The simulated coaster cannot measure its stack |
| `panic` | Make the firmware panic, to check that a test then fails. There is no reply |
| `reset` | Restart the coaster |

**How inputs are injected.** The three encoder lines have 5.1 kΩ pull-ups, and the contacts connect them to ground.
Interrupts, the debouncer and the encoder decoder are all tested. Using the physical knob at the same time does no harm.

- **Button:** its line is high until it is pressed. The command overrides the pad's output so that the RP2040 itself
  pulls the line low, then lets go. The pin voltage really changes.
- **Encoder:** each step changes both lines, and the knob can rest with both contacts closed. Pulling a line low then
  does nothing, and driving it high would short the RP2040's output to ground. The command therefore overrides the level
  that the chip reads from the pin, and the one that its interrupt sees. The pin voltage does not change. The command lets
  go at its end if the lines are then as the knob itself has them, which is after an even number of steps in all. Until
  then, the physical knob has no effect.

**How weights are injected.** The replacement is at `AsyncStrainGaugeInterface`, the lowest software level above the
HX711 driver. Filtering, calibration and drink detection therefore run as normal. `weight set` converts grams to counts
with the stored calibration, and is refused if there is none.

## 5. Display capture

A **recorder** sits between the `sh1106` driver and its I2C interface. It forwards everything and keeps a copy of what the
display accepted. Behind it, `ChangedRows` leaves out rows that the display already holds. The copy is still the whole
picture.

```mermaid
flowchart LR
    screens["Screens"] --> gm["sh1106 GraphicsMode"] --> rec["Recorder"]
    rec --> rows["ChangedRows"] --> i2c["I2C"] --> panel["Display"]
    rec --> mir["DISPLAY_MIRROR<br/>static, about 1 KB"]
    mir -- "test image: display dump" --> usb["USB serial"]
    mir -- "either image: memory read" --> swd["SWD"]
    usb --> png["PNG"]
    swd --> png
```

- **What it stores:** 1024 bytes of pixels, a frame counter, on/off state and contrast, in a fixed, unmangled static.
  The test program finds its address in the ELF file. `DisplayMirror` in `smartcoaster-core` documents the layout.
- **In both images:** it costs about 1 KB of RAM and lets the release image be checked over SWD while it runs.
- **Whole frames only:** the counter is odd while a frame is being written and even when it is complete. A reader accepts
  a frame only if the counter is even and the same before and after reading. If the display stops answering part-way
  through a frame, the counter stays odd until the next complete one.
- **Transfer:** `display dump` sends 16 lines of 64 bytes in hexadecimal, each with the usual CRC. That is about
  2.4 KB, and took 16 ms over USB on a coaster.
- **Same decoder everywhere:** L2, L3 and L4 all produce the same PNG format and can share reference images.
- **Trial:** a recorder of this design, run against the real `sh1106` 0.5.0 driver on a computer, matched the drawn image
  in all 8,192 pixels. The driver writes from column 2 of the controller's 132, so the recorder removes that offset.
- **Trial on a coaster:** over SWD, a release build gave every frame that it drew, about 5 a second in test mode, while
  the firmware ran at full speed. Menu screens matched their reference images in every pixel. One read takes about 19 ms.
  In test mode the counter is odd for about half of the time, so a reader must try again until it gets a whole frame
  ([DR-0020](decisions/DR-0020-encoder-input-override.md)).

**How tests compare a capture:**

1. Wait until the screen is stable or a condition is met, with a time limit.
2. Mask areas that change by themselves, such as the clock, and compare the rest exactly.
3. Save every capture with the results, whether it passed or failed.

The capture shows what the coaster sent to the display. It does not show that the panel lit up (section 10).

**The bootloader** has no mirror. Its display driver keeps the picture in the data of the display task, and the ELF file
says where that is. The test program looks for the reference image there. The bootloader logs an error if it cannot send a
picture, and that fails the test.

## 6. On-target test rig

```mermaid
flowchart LR
    subgraph host["Rig computer"]
        ot["smartcoaster-on-target<br/>test program"]
        prs["probe-rs library"]
        ldr["firmware-loader-cli"]
        ot --> prs
        ot --> ldr
    end
    dbg["Debug probe<br/>SWD"]
    subgraph dut["Smart Coaster, PCB revision 1"]
        h5["H5 SWD"]
        usb["USB-C"]
    end
    prs --> dbg
    ot -- "test commands" --> usb
    dbg --> h5
    ldr -- "firmware update" --> usb
    host -- "power" --> usb
```

| Connection | Used for |
|---|---|
| SWD (H5: 3 SWDIO, 2 ground, 1 SWCLK) | Flashing, reset, `defmt` log, reading `DISPLAY_MIRROR`, operating inputs on the release image |
| USB | Power, test commands on the test image, and firmware update in the bootloader |

- **Equipment:** one coaster with scale, display and LEDs fitted, used only for testing, one SWD probe that
  `probe-rs` supports, such as the Raspberry Pi Debug Probe, and a USB data cable. No other wiring is needed.
- **Choosing the port:** the test program finds the coaster by VID, PID and product name, never by taking the first serial
  port. It passes the bootloader's port to `firmware-loader-cli` with `--port`.
- **Physical set-up:** keep the coaster still, with nothing on it. Tests that need a load inject it.
- **Test program:** a Rust crate in this workspace, `smartcoaster-on-target` (section 6.1).
- **Known start:** each run erases the settings, history and error log area (2 MB + 56 KB at `0x10DF2000`) and the
  bootloader's state sector (4 KB at `0x10010000`), and flashes the bootloader and application. An update that an earlier
  run left unfinished therefore has no effect. Tests that change settings restore them.
- **Real power cuts:** a USB hub whose power can be switched from the test program, for example with `uhubctl`. It may
  switch all its ports together, because everything on it goes off at the same time. Without one, SWD reset stands in for
  a power cycle. Points that matter:
  - Put both the coaster and the debug probe on switched ports and turn both off. A powered probe can feed the coaster
    through its SWD lines, so the coaster would not lose power fully.
  - Leave the battery header (H2) empty.
  - Keep anything the rig computer needs, such as its disk, keyboard or network adapter, off the switched ports.
  - Some hubs cut only the data connection. When the rig is built, measure that 3.3 V on the coaster really falls to near
    zero.
  - The serial port disappears with the power. The test program reconnects to it, and to the probe, afterwards.

### 6.1 Test program

- **One program, one probe connection.** It holds a single `probe-rs` session for the whole run, and uses it to flash,
  reset, read the `defmt` log, read the display and operate inputs. Separate tools would compete for the probe. Each new
  connection also stops the firmware for 30 to 60 ms.
- **Send each write at once.** `probe-rs` holds back writes until the next read. The program calls `flush()` after each
  write to an input, or a press can start late and last no time at all.
- **The log is read all the time.** A thread reads it every few milliseconds. It makes the application wait when the log
  buffer (1 KB) is full, so that no message is lost. It only looks at the bootloader's log and does not write to it, because
  the application uses the same RAM afterwards. The one exception is while the command-line tool sends an image: the
  program then empties the buffer, which would be full after a few parts. The last few milliseconds of the bootloader's log
  can be missed.
- **What fails a test, besides its own checks:** an error-level message that the test does not expect, a panic, a hard
  fault, a restart that the test did not ask for, and a log that is damaged or incomplete, that can no longer be read, or
  that has no message of the application.
- **Tests run one at a time, in a fixed order.** This is an ordinary binary with its own list of tests, not `cargo test`
  or `cargo nextest`, which would reconnect to the coaster for every test.
- **Each test** is a function registered with its ID, requirement IDs, time limit and image (test or release). It gets a
  `Coaster` object with methods such as `click()`, `turn(n)`, `set_weight(g)`, `wait_for_screen(image)` and
  `power_cycle()`.
- **Clean-up is automatic.** Before each test the program restores a known state: default settings, no faults, inputs let
  go, the real scale. It resets the coaster with the probe, which does all of this except the settings. For those, it
  erases the settings area (8 KB at `0x10FFE000`) while the processor is halted. The history stays, so a test compares
  totals with the one at its start, or clears the history. A test that sets the clock puts it back to the right time at
  its end, unless the coaster has stopped or the time limit has passed. A panic in a test is caught, recorded as a
  failure, and the run continues.
- **Measured values:** a test can add lines with what it measured to the output and to the JUnit file.
- **Long replies:** `commands.txt` keeps only the first and last lines of a reply of more than 200 lines.
- **No old screens.** Before each reset the program overwrites `DISPLAY_MIRROR` and the marks of both logs in RAM. RAM
  keeps its contents through a reset, so a test could otherwise accept a screen from before it.
- **Shared code.** Message, log and settings types, reference images and image comparison come from the same crates as the
  off-device tests, so there is no second copy to maintain. A test sets up the clock, the targets and the drinks that an
  image needs, so that the whole screen matches, except for a clock that goes on by itself.
- **Reading text:** the values on the About and heap screens, and the clock in test mode, differ with the build or from
  second to second. No image can hold them, so the program reads the text in those rows, with the font that the screens
  use, and compares it with the replies to commands.
- **Two connections behind one trait.** `Coaster` works over USB serial to a real coaster, or over a pseudo-terminal to the
  simulated one. The SIM tests in section 3.5 use it in CI.
- **Output:** the JSON report and JUnit file (section 8.2), and the evidence zip. So far, there is a folder with the
  JUnit file and, for each test, the log, the commands and replies, and the screens as PNG. The JSON report and the zip
  are not built yet.
- **For the rig computer:** `cargo xtask build on-target` makes one file for 64-bit ARM Linux, such as a Raspberry Pi 5. It
  can be built on any computer, needs no other files than the two firmware images, and CI keeps a copy.
- **Checking the program itself:** `--self-check` makes a real coaster log an error and then panic. It succeeds only if
  the program reports both as failures.
- **Trying things by hand:** `cargo xtask on-target shell` opens an interactive prompt that accepts the section 4 commands
  and can save the display as a PNG. It is not built yet.
- **Release files:** `--release <folder>` runs the RT tests on the files of a release: `smartcoaster-bootloader` and
  `smartcoaster-application`, each as `.bin` and `.elf`, and `SHA256SUMS`. It flashes the `.bin` files. The `.elf` files
  give addresses and the texts of the log, and must be from the same build. `--commit <hash>` gives the commit that the
  files must be from. The expected versions come from the source of the test program. Without `--release`, the HT tests
  run.
- **Files for RT-04 to RT-08:** `--loader <file>` is the command-line tool. `--never-confirms <file>` is the ELF file of
  the fixture application (section 7.2). `--previous <folder>` has the files of the previous release. The program knows
  their SHA-256, and refuses others. `cargo xtask on-target` builds the first two. `cargo xtask build on-target` builds
  them for the Raspberry Pi.
- **Recovery:** RT-04 to RT-08 replace the firmware. After each of them, whether it passed, failed or panicked, the
  program stops the command-line tool, flashes the release files again, compares them, erases the settings, history and
  state sector, and waits for the wait screen. If that does not work, the test fails and no other test is started. A run
  that is cut off leaves the coaster as it was at that moment. The next run starts by flashing it, which needs only SWD.
- **Reading flash:** only while the processor is halted at the first instruction of the bootloader. Flash can be read
  there, and nothing writes to it. The program resets the coaster to get there. In the boot ROM, flash reads as zeros, and
  while the application runs it may be writing (OI-0018).
- **Selecting tests:** `--only HT-04` runs one test. Such a report is a trial, which the gate refuses.

### 6.2 Operating the release image over SWD

The debug port can write the pins' control registers while the firmware runs, in the ways that section 4.2 describes:

| Input | Register | Low | High | Let go |
|---|---|---|---|---|
| Encoder A (GPIO23) | `0x400140BC` | `0x20020005` | `0x30030005` | `0x00000005` |
| Encoder B (GPIO24) | `0x400140C4` | `0x20020005` | `0x30030005` | `0x00000005` |
| Button (GPIO25) | `0x400140CC` | `0x00003205` | Let go | `0x00000005` |

**One encoder step:**

1. Before the first step, read the real levels from `GPIO_IN` (`0xD0000004`), and override both lines to those levels.
2. Change one line to the other level, wait 2 ms, then change the other line. A first is clockwise, B first is
   anticlockwise.
3. Wait for the rest of the step's time. At 10 and at 50 steps per second, no step was lost.
4. Let go only when the overridden levels are the real ones, which is after an even number of steps. Otherwise, letting
   go counts as another step.

**At start-up.** Firmware sets these registers when it starts, so a press must begin after that. The bootloader reads the
button immediately after setting it up. The update-mode test therefore resets and halts the processor, and sets a data
watchpoint on writes to the button's register. When the processor stops there, the test removes the watchpoint, pulls the
line low, and continues. This needs no address from the bootloader's ELF file. The watchpoint works only if bit 24 of
`DEMCR` (`0xE000EDFC`) is set.

Tests that only need update mode could instead write the bootloader's "update requested" value (`0xE0`) to its state
sector at `0x10010000`. This works on a coaster (OI-0015), but does not test the button.

All of the values in the table were tried on a coaster with PCB revision 1
([DR-0020](decisions/DR-0020-encoder-input-override.md)).

## 7. On-target tests

**Applied to every test:** the `defmt` log is recorded. A panic, an unexpected reset or an unexpected error-level message
fails the test, even if its own checks pass.

### 7.1 Test image

| ID | Test | Pass when |
|---|---|---|
| HT-01 | Start-up | The monitoring wait screen appears within 5 s, with the display on; no errors in the log |
| HT-02 | Real scale | For 60 s at rest, then 60 s in which settings are saved all the time: readings arrive at least 4 times per second; with no load they stay within 2.5 g of the middle one, except for at most 1% false readings, more than 10 g away; no driver errors; the scale's clock line is never high for more than 60 µs |
| HT-03 | Calibration | Following the screens with injected loads gives a 500 g reading within 1 g, and it survives a reset |
| HT-04 | Drink cycle | Place 400 g, lift, replace at 250 g: total rises by 150 ml. Refill leaves it unchanged. A 9 g change while the vessel stands on the coaster is ignored |
| HT-05 | Rates and targets | Day average, last-hour figure and both target types match values calculated by the test, with the clock moved on between drinks. A new target counts at once. The total and last-hour figure survive a reset |
| HT-06 | Midnight | Clock set to 23:59:50; the total resets, and the screen shows it within 60 s of midnight, with 2 s more for the clock's whole seconds and the drawing. The first drink of the new day counts alone, also after a reset |
| HT-07 | Monitoring layouts | Each of the five layouts matches its reference image, with and without a vessel and in both target modes, and once with the date and time; the choice survives a reset |
| HT-08 | Input | 200 encoder steps in each direction and 100 presses, at normal and fast speeds: none lost at normal speed, no panic at any speed, and each step at normal speed is on the screen within 200 ms |
| HT-09 | Menu | A press opens the menu at its first item. Every item is reached with the encoder, in both directions, and matches its reference image. Back and Exit work |
| HT-10 | Settings | Every setting is changed through the screens, takes effect, and survives a reset. Cancel changes nothing. Each option and each field matches its reference image. With a timeout of 5 minutes, the display goes off after 5 minutes ± 5 s. The monitoring layout is in HT-07, and calibration in HT-03 |
| HT-11 | Date and time | Setting them through the screens changes the clock chip, and Cancel does not; each field matches its reference image; time keeps running across a reset, to within 2 s |
| HT-12 | History | Fill the log past its limit; the oldest records go, and the rest read back with none missing, for at least 28 days. There is a record of each minute while it fills, and one of a drink. Clearing asks first and defaults to "No"; after "Yes" the records and the total are gone |
| HT-13 | Monitoring during settings | 10 minutes in the menu with drinks injected; totals are right and input still works |
| HT-14 | Display timeout | With a 5-minute timeout the monitoring screen blanks at 5 minutes ± 5 s, and wakes on input, which does nothing else, and when a vessel is lifted |
| HT-15 | LEDs | The colours sent match the state and thresholds, to within one step; 240 ± 24 updates per second, including during a 60-second log read |
| HT-16 | Scale fault | The error screen and LED pattern appear, and input still works |
| HT-17 | Test mode, About and heap screens | Values match `status`, `rtc get`, `version` and `mem`; a 2 s hold leaves test mode, and a 1.5 s hold does not |
| HT-18 | Load | 15 minutes of combined drinks, menu use and log writes: every task keeps running, input reaches the screen within 500 ms, heap returns to its starting level, and stack has at least 25% spare |

### 7.2 Release image and bootloader

These use the exact files to be released, controlled only by SWD and USB.

| ID | Test | Pass when |
|---|---|---|
| RT-01 | Identity | SHA-256 of each file matches `SHA256SUMS`; the About screen shows the package version, the versions of the application and bootloader, the commit with no local changes, the release tag and the licence |
| RT-02 | Start-up and use | Starts to the wait screen; every 30 s for 5 minutes, the menu opens, scrolls over its first page and closes, and each screen matches its reference; no panic |
| RT-03 | Enter update mode | Holding the button enters it after 2 s ± 0.2 s, and it stays; releasing after 1 s starts the application; choosing it in the menu enters it, and a reset then starts the application; screens match their references |
| RT-04 | Update over USB | Flash the previous release, both bootloader and application, with settings and history in the format that it uses, and start it. Then update with `firmware-loader-cli`. The new application is installed and runs, and the settings and history are kept. With the bootloader of v2026.1.0, the menu does not offer update mode |
| RT-05 | Damaged or too large image | A wrong hash is refused, the tool reports failure, and the old application still runs. An image announced as one byte over 2 MB is refused before any chunk. The test changes the announced hash or size on its way from the tool to the coaster |
| RT-06 | Interrupted transfer | Reset part-way through; the old application still runs and a second attempt succeeds. Stop the tool part-way through; a second attempt succeeds without a reset |
| RT-07 | Interrupted installation | Reset at 10 points during the swap of one update from the previous application. The stored progress shows that each reset was during the swap. The new application is then installed without a wrong byte, and runs |
| RT-08 | Rollback | Install a test application that never confirms it started, and see it run. After the next reset the previous version is installed again and runs, also after one more reset |
| RT-09 | USB identity | In update mode the coaster appears within 5 s as a serial device with the expected IDs and names, and its port opens. Before that, no such device is there |
| RT-10 | Display holds its data line | Over SWD, work the display pins by hand until the display holds SDA low, then reset. The application starts and the screen is right. With SDA pulled low while the application runs, the other tasks keep running |
| RT-11 | Clock chip holds its data line | Over SWD, work the clock's pins by hand until the clock chip holds SDA low, then reset. The application starts and the time is right. With SDA held low while the application runs, the other tasks keep running, and the time comes back when it is let go |

RT-08 uses a small fixture application, `smartcoaster-never-confirms`. It is kept in the repository and never released.

An SWD reset does not turn off the flash chip, which finishes the erase or write that it has started. RT-06 and RT-07
therefore do not test a sector that is only partly erased or written, as a real power cut can leave it.

## 8. CI and the release gate

### 8.1 Jobs

```mermaid
flowchart LR
    tag["Tag v*"] --> ci["All CI jobs"]
    ci -- passed --> draft["release job<br/>draft with files<br/>and SHA256SUMS"]
    draft --> run["Run on the rig<br/>by a person"]
    run -- "report" --> up["Report added<br/>to the draft"]
    up --> gate{"publish workflow<br/>checks the report"}
    gate -- accepted --> pub["Release published"]
    gate -- refused --> stop["Stays a draft<br/>reasons listed"]
```

| Job | Contents | Runs on | Time target |
|---|---|---|---|
| `static` | ST-1 and ST-5 to ST-7 | Every pull request, push to `main` and tag | 5 min |
| `unit and component` | UT, CT, UI, XFR | Same | 5 min |
| `system` | SIM, CLI, and the tests of the on-target test program | Same | 10 min |
| `web` | WEB | Same | 5 min |
| `build` | ST-2, then ST-3 and ST-4 on the files it built; stores the release files, the test image and the other files for the on-target tests | Same | As today |
| `release` | Creates the draft, as today, and adds `SHA256SUMS` covering the release files. The test image is added with step 2 of section 8.2 | `v*` tag, after all the jobs above | 1 min |
| `publish` | Checks the on-target report, then publishes the draft | Started by hand for a tag | 2 min |

The on-target suite (HT and RT) is not a CI job. Its time target is 90 minutes. All times are targets to design towards,
not measurements.

### 8.2 Release steps and the gate

1. Set the versions and push the `v*` tag, as the [release process](RELEASE_PROCESS.md) says. CI builds and tests, then
   creates the draft release.
2. On the rig computer, check out the tag and run `cargo xtask on-target <tag>`. It downloads the built files, checks
   them against `SHA256SUMS`, runs HT and RT, and writes the report. It never rebuilds the files.
3. Do the manual checks in section 10. The command asks for each result and adds it to the report.
4. Run `cargo xtask on-target upload <tag>` to add the report to the draft release.
5. Start the `publish` workflow for the tag. It publishes the release only if the report is accepted.

**The report** is `on-target-report.json`, with a zip of the evidence: JUnit file, `defmt` logs, command transcript and all
screen captures. Both stay attached to the release. The JSON holds:

- Report format version, tag, commit, and whether the test source had local changes
- SHA-256 of every file tested, including the test image and the previous release used for RT-04
- Rig details: PCB revision, probe, tool versions, and whether power was really switched
- Start and end time, and who ran it
- One entry per test: ID, result, duration, number of attempts, and the issue number for an expected failure
- Manual check results
- SHA-256 of the evidence zip

**The gate refuses the report if any of these is true:**

| Check | Refused when |
|---|---|
| Right files | A SHA-256 in the report differs from the file attached to the draft, or from `SHA256SUMS` |
| Right tests | The commit is not the tagged commit, or the test source had local changes |
| Complete | A test in the tagged commit's list is missing, skipped or did not run |
| Passed | Any test failed, apart from HT tests marked as expected failures (section 8.3) |
| Honest retries | A test was repeated for any reason other than a recorded rig fault, or more than once |
| Manual checks | One is missing or failed |
| Evidence | The zip is missing or its SHA-256 differs |

The list of required tests comes from the tagged source, not from the report, so leaving a test out cannot go unnoticed.

**Other rules:**

- `cargo xtask on-target`, with no tag, builds the bootloader and test image from the working folder and runs the suite on
  them. `--bootloader <file>` and `--image <file>` use files that are built already. Such a report is marked as a trial,
  and the gate refuses it.
- Until testing by tag is built, download the files of the draft into a folder, check out the tag, and run
  `cargo xtask on-target --release <folder>`. This is a trial too.
- `cargo xtask on-target check <report>` runs the gate's checks locally, using the same code.
- `web-interface-v*` releases need the `web` job, but no on-target report.

**Security.** No GitHub runner is connected to the rig, so nothing submitted to this public repository can run there. A
person chooses the tag to test. The `publish` workflow only reads the report as data.

**What the gate cannot do:**

- It checks that a report is complete and matches the files. It cannot prove that the tests were really run, because
  anyone with write access could create a report.
- GitHub still lets a maintainer publish a draft by hand, without the gate. The rule is to publish only through the
  workflow. A published firmware release with no accepted report is visible, because the report is missing from it.

### 8.3 Tests for known bugs

- A test for an open bug is written to check the correct behaviour and marked as an expected failure with its issue
  number.
- Off device, the mark is `#[should_panic(expected = "issue #10:")]`, and only the check that fails because of the bug has
  `issue #10:` in its message. A failure anywhere else in the test is still a failure. `clippy` refuses `#[should_panic]`
  without an expected message.
- If such a test starts to pass, the run fails until the mark is removed. Fixed bugs therefore gain a permanent test.
- Expected failures are listed in the on-target report. The gate refuses an expected failure in RT.

## 9. Requirement coverage

Tests carry the IDs of the requirements they check, for example `#[req("MON-05")]`. A small attribute macro in
`smartcoaster-test-macros` checks the form of the ID and leaves the test unchanged. The on-target program also lists the
IDs with `--list`. The web page tests have the IDs at the start of their names. A test of a shared helper that no
requirement describes, such as UT-UTIL, has no ID.

ST-6 collects the IDs from the source, and compares them with the tables below and with REQUIREMENTS.md. It fails if:

- an Implemented or Partial requirement has no row, or another requirement has one
- a row names an off-device suite in which no test has that ID. The first comment of a test file starts with the name of
  its suite. For a static check, such as ST-2, it only checks that section 3.1 lists it
- every test with that ID is an expected failure (section 8.3) or is ignored
- a test has an ID that is not in REQUIREMENTS.md

**Requirements that only a coaster can show.** These have `-` under "Off device", and the last column says what will show
them. ST-6 does not fail for them, but lists them as "not checked yet" on every run. It does fail if a test has the ID of
such a requirement, because the row is then out of date, or if both columns are `-`. A new `-` is a change to this plan,
so the developer must approve it. When the on-target tests exist, ST-6 will also need a test for each on-target ID
(OI-0014).

The tables cover every requirement that is Implemented or Partial. A Planned requirement gains a row, and its tests, in
the pull request that builds it.

**Weighing and calibration**

| Requirement | Off device | On target |
|---|---|---|
| WGH-01 | CT-WGH | HT-02 |
| WGH-02 | CT-APP, SIM-CAL, UI-SET | HT-03 |
| WGH-03 | UT-WGH, CT-WGH | HT-03 |
| WGH-04 | UT-WGH, CT-STO, SIM-CAL | HT-03 |
| WGH-05 | UT-WGH, CT-WGH, CT-MON, CT-APP, SIM-CAL, SIM-ERR | HT-16 |

**Drink monitoring**

| Requirement | Off device | On target |
|---|---|---|
| MON-01 | CT-MON | HT-04 |
| MON-02 | CT-MON | HT-04 |
| MON-03 | UT-CALC, CT-MON, SIM-ERR | HT-04 |
| MON-04 | CT-MON, SIM-DAY | HT-04 |
| MON-05 | UT-CALC, CT-MON, SIM-DAY | HT-06 |
| MON-06 | UT-CALC | HT-05 |
| MON-07 | UT-CALC, CT-MON, CT-STO | HT-05 |
| MON-08 | UT-CALC, CT-MON, CT-STO, SIM-DAY | HT-05 |
| MON-09 | CT-MON, CT-APP, SIM-SET | HT-13 |

**Targets**

| Requirement | Off device | On target |
|---|---|---|
| TGT-01 | CT-MON, SIM-SET | HT-05 |
| TGT-02 | UT-SET, UI-SET | HT-10 |
| TGT-03 | UT-SET, SIM-SET | HT-10 |
| TGT-04 | UT-CALC | HT-05 |
| TGT-05 | CT-MON | HT-05 |
| TGT-06 | CT-MON | HT-05 |

**Display**

| Requirement | Off device | On target |
|---|---|---|
| DSP-01 | UI-MON | HT-07 |
| DSP-02 | CT-APP, SIM-SET, SIM-SOAK | HT-07, HT-08 |
| DSP-03 | UI-MON | HT-07 |
| DSP-04 | UI-MON | HT-07 |
| DSP-05 | UI-MON | HT-07 |
| DSP-06 | UI-MON | HT-07 |
| DSP-07 | UI-MON | HT-07 |
| DSP-08 | CT-APP, CT-STO, SIM-SET | HT-07 |
| DSP-09 | UI-MON | HT-07 |
| DSP-10 | CT-APP, CT-DSP, SIM-SET | HT-14 |
| DSP-17 | CT-MON, UI-MON, SIM-ERR | HT-16 |
| DSP-18 | UT-BUS, CT-DSP | HT-08 |
| DSP-19 | CT-DSP | - |

**Settings and input**

| Requirement | Off device | On target |
|---|---|---|
| SET-01 | CT-HMI | HT-08 |
| SET-02 | CT-APP | HT-09, RT-02 |
| SET-03 | UI-MENU | HT-09 |
| SET-04 | CT-MON, UI-MENU, SIM-SET | HT-09 |
| SET-05 | UI-MENU, SIM-SET | HT-09 |
| SET-06 | UT-SET, SIM-SET | HT-10 |
| SET-07 | UT-SET, SIM-SET | HT-10, HT-14 |
| SET-08 | UT-SET, CT-LED | HT-10 |
| SET-09 | UI-SET, CT-APP | HT-10, HT-11 |
| SET-10 | UI-SET, CT-STO | HT-12 |
| SET-12 | UI-SET | HT-17, RT-01 |
| SET-15 | CT-MON, CT-APP, UI-MENU, UI-SET, SIM-SET | HT-10 |

**LEDs**

| Requirement | Off device | On target |
|---|---|---|
| LED-01 | CT-LED, SIM-SET | HT-15 |
| LED-02 | CT-LED, SIM-ERR | HT-15, HT-16 |
| LED-03 | CT-LED | HT-15 |

**Time**

| Requirement | Off device | On target |
|---|---|---|
| TIM-01 | CT-RTC | HT-11 |
| TIM-02 | UI-SET, CT-RTC | HT-11 |

**Storage**

| Requirement | Off device | On target |
|---|---|---|
| NVM-01 | CT-STO, SIM-SET | HT-10 |
| NVM-02 | UT-LOG, UT-SET, CT-STO | RT-04 |
| NVM-03 | CT-MON, SIM-DAY | HT-12 |
| NVM-04 | CT-STO | HT-12 |
| NVM-05 | CT-STO | HT-15, HT-18 |
| NVM-08 | UT-ERR, CT-STO, CT-WGH, CT-RTC, CT-APP, UI-SET, SIM-ERR | HT-16 |

**Bootloader**

| Requirement | Off device | On target |
|---|---|---|
| BOOT-01 | XFR | RT-03 |
| BOOT-02 | UI-BOOT | RT-03 |
| BOOT-03 | XFR | RT-04, RT-09 |
| BOOT-04 | UT-MSG, UT-HOST, XFR | RT-04 |
| BOOT-05 | UT-HOST, XFR | RT-05 |
| BOOT-06 | XFR | RT-08 |
| BOOT-07 | UT-MSG, UT-HOST, XFR, ST-2 | RT-04 |
| BOOT-09 | UI-MENU, UI-SET, CT-APP, CT-STO, XFR, SIM-SET | RT-03, RT-04 |
| BOOT-10 | XFR | RT-05 |
| BOOT-11 | UT-BUS, CT-RTC | RT-07, RT-10, RT-11 |
| BOOT-12 | XFR, WEB | RT-06 |
| BOOT-13 | UT-MSG, UT-HOST, XFR, CLI | RT-04 |

**Host tools**

| Requirement | Off device | On target |
|---|---|---|
| HOST-01 | UT-HOST, CLI, ST-2 | RT-04 |
| HOST-02 | CLI | RT-04 |
| HOST-03 | WEB | - |
| HOST-04 | UT-HOST, CLI, WEB | RT-05 |
| HOST-05 | WEB | - |
| HOST-06 | UT-HOST, CLI, WEB | - |
| HOST-07 | UT-HOST, CLI, WEB | - |
| HOST-08 | UT-HOST, CLI, WEB | - |

**System**

| Requirement | Off device | On target |
|---|---|---|
| SYS-01 | - | HT-01, HT-02, HT-11, HT-15 |
| SYS-02 | CT-APP, UI-SET | HT-17 |
| SYS-03 | UI-SET | HT-17 |
| SYS-04 | - | HT-15, HT-18 |
| SYS-05 | ST-2 | - |
| SYS-06 | - | Shown by the release workflow running |
| SYS-08 | UT-CALC | - |
| SYS-09 | SIM-CLI, ST-2 | HT-04, HT-08, HT-16, HT-17 |
| SYS-10 | SIM-CLI | HT-07, RT-03 |
| SYS-11 | ST-4 | - |
| SYS-13 | ST-7 | RT-01 |

## 10. What automation does not cover

| Gap | Handling |
|---|---|
| The panel shows what was sent to it | Manual look at each release: test mode, one monitoring screen |
| The LEDs light with the right colours; the LED data line gives no feedback | Same manual look |
| The load cell measures a real mass correctly | Manual check with a 500 g mass, for each release and after hardware changes |
| The feel of the encoder and button | Manual, after hardware changes |
| Real power loss, if the rig has no switchable USB power | SWD reset. The report records it |
| Clock accuracy and battery backup | Manual, once per hardware revision |
| Windows and macOS command-line tool with a real coaster | CI builds them and tests the shared code; manual check when serial code changes |
| Web Serial in a real browser with a real coaster | Manual check for each web page release |
| Enclosure (HW-01, HW-02) | Inspection |

The manual checks for a firmware release take a few minutes. Their results go in the on-target report,
and the gate requires them.

## 11. Delivery order

Each stage is useful by itself.

| Stage | Work | Result |
|---|---|---|
| 1 | L0 checks; UT-MSG, UT-HOST and UT-UTIL; add the test jobs to CI | Real tests in CI with no change to the firmware |
| 2 | T1 to T4; UT-CALC, UT-WGH, UT-SET, UT-LOG; CT tests | Core behaviour covered; SYS-08 met |
| 3 | T5 and T6; golden images; simulated coaster with the command interface; XFR, CLI and WEB | All off-device layers in place |
| 4 | T7; try the USB command interface, pad override and capture on a coaster; build the rig; HT-01 to HT-04 | First on-target results, started by hand |
| 5 | Remaining HT and RT tests; the report | Full on-target suite, producing reports |
| 6 | The `publish` workflow, once the suite has run cleanly 5 times in a row | Release gate active |
