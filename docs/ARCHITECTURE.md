# Smart Coaster Firmware Architecture

This document describes how the Smart Coaster software is built and how it behaves at run time. It covers the
application, the bootloader, the shared crates and the host update tools.

- **Baseline:** commit `fcaa84b`, application 0.3.1, bootloader 0.4.0.
- **Related documents:** [REQUIREMENTS.md](REQUIREMENTS.md) says what the system must do.
  [UI_SPECIFICATION.md](UI_SPECIFICATION.md) describes the screens, controls and LEDs.
  This document replaces [DESIGN_NOTES.md](archive/DESIGN_NOTES.md) and
  [MESSAGE_SPECS.md](archive/MESSAGE_SPECS.md), which are kept in the archive.
- **Source of the content:** this describes the code as it is, not as it is planned. It was written by reading the
  code. Timings marked *calculated* have not been measured on a device.

Paths are relative to the repository root. `APP` means `smartcoaster-application/src`, `CORE` means
`smartcoaster-core/src` and `BL` means `smartcoaster-bootloader/src`.

## Contents

1. [System context](#1-system-context)
2. [Hardware](#2-hardware)
3. [Code structure](#3-code-structure)
4. [Tasks and executors](#4-tasks-and-executors)
5. [Communication between tasks](#5-communication-between-tasks)
6. [Memory and stored data](#6-memory-and-stored-data)
7. [Application behaviour](#7-application-behaviour)
8. [Bootloader and firmware update](#8-bootloader-and-firmware-update)
9. [Build and release](#9-build-and-release)
10. [Common design rules](#10-common-design-rules)
11. [How to extend the firmware](#11-how-to-extend-the-firmware)

## 1. System context

The coaster weighs a drinking vessel, works out how much has been drunk, and shows progress against a target on a
small display and a ring of LEDs. It works on its own. A computer is only needed to update the firmware.

```mermaid
flowchart LR
    user(["User"])
    dev(["Developer"])
    subgraph coaster["Smart Coaster"]
        app["Application"]
        bl["Bootloader"]
    end
    subgraph host["Computer"]
        web["Web page<br/>(Web Serial + WASM)"]
        cli["firmware-loader-cli"]
    end
    gh["GitHub<br/>releases and Pages"]

    user -- "vessel, encoder, button" --> app
    app -- "display, LEDs" --> user
    user -- "hold button at power-on" --> bl
    web -- "USB serial" --> bl
    cli -- "USB serial" --> bl
    gh -- "page and latest firmware" --> web
    gh -- "firmware and tool downloads" --> cli
    dev -- "tags a release" --> gh
    dev -- "debug probe (probe-rs)" --> coaster
```

Only the bootloader uses USB data. The application does not start the USB peripheral, except in the test image, which
takes test commands over it (section 9).

## 2. Hardware

The target is PCB revision 1, selected by the `pcb_rev1` feature. The design is in
[smart-coaster-hw](https://github.com/paulhampson/smart-coaster-hw).

```mermaid
flowchart LR
    subgraph mcu["RP2040"]
        core0["Core 0<br/>(core 1 is unused)"]
        i2c0["I2C0"]
        i2c1["I2C1"]
        pio["PIO0 + DMA_CH0"]
        gpio["GPIO"]
        qspi["QSPI flash interface"]
        usbp["USB (bootloader and test image)"]
    end
    oled["SH1106 OLED<br/>128 x 64"]
    rtc["DS3231<br/>real-time clock"]
    leds["12 x WS2812 LEDs"]
    enc["Rotary encoder<br/>and push button"]
    hx["HX711 ADC"]
    cell["Load cell"]
    flash["16 MB flash"]

    i2c0 --- oled
    i2c1 --- rtc
    pio --- leds
    gpio --- enc
    gpio --- hx
    hx --- cell
    qspi --- flash
```

| Function | Pins | Peripheral |
|---|---|---|
| Display SDA, SCL | 20, 21 | I2C0 |
| Clock SDA, SCL | 2, 3 | I2C1 |
| LED data, LED power enable | 18, 15 | PIO0, DMA_CH0 |
| Load cell clock, data | 16, 17 | GPIO, driven in software |
| Encoder DT, CLK | 24, 23 | GPIO, pull-up |
| Push button | 25 | GPIO, pull-up, pressed = low |

Pins are grouped with `assign_resources!` in `APP/main.rs`, so each task owns only the pins it needs. The
bootloader declares the same display and input pins in `BL/main.rs`; keep the two in step.

## 3. Code structure

### 3.1 Workspace crates

```mermaid
flowchart TD
    subgraph device["Runs on the coaster (no_std)"]
        app["smartcoaster-application"]
        bl["smartcoaster-bootloader"]
    end
    subgraph shared["Shared: runs on both"]
        appcore["smartcoaster-core<br/>application logic with no hardware types"]
        blcore["smartcoaster-bootloader-core<br/>button check, firmware download loop"]
        msgs["smartcoaster-messages<br/>update protocol"]
        utils["smartcoaster-shared-utils<br/>message and bootloader screens,<br/>I2C bus protection"]
    end
    subgraph hostside["Runs on a computer"]
        core["smartcoaster-host-core<br/>update session logic"]
        cli["firmware-loader-cli"]
        web["web-interface<br/>HTML and JavaScript"]
    end
    menu["simple-embedded-graphics-menu<br/>(separate repository)"]
    xtask["xtask<br/>build and flash commands"]
    tm["smartcoaster-test-macros<br/>requirement tags on tests"]
    blsim["smartcoaster-bootloader-sim<br/>simulated coaster in update mode, for tests"]
    appsim["smartcoaster-sim<br/>simulated coaster that runs the application, for tests"]
    ot["smartcoaster-on-target<br/>tests on a real coaster"]
    tt["smartcoaster-timer-tests<br/>tests with the coaster's executor and timer queue"]

    app --> appcore
    app -- "image version" --> msgs
    appcore --> utils
    appcore --> menu
    bl --> blcore
    bl --> utils
    blcore --> utils
    blcore --> msgs
    blsim --> blcore
    appsim --> appcore
    ot --> appcore
    ot -- "test commands" --> appsim
    tt --> appcore
    core --> msgs
    cli --> core
    web -- "WASM build" --> core
    xtask -- "image version" --> msgs
    xtask -. "builds" .-> device
    xtask -. "builds" .-> hostside
```

`smartcoaster-messages` is used at both ends of the USB link, so the device and host cannot disagree about the
message format if they are built from the same version.

`smartcoaster-core` holds all the application logic. It names no RP2040 type, and reaches the hardware through traits. It
builds for the coaster and for a computer, so that it can be tested in CI. `smartcoaster-application` holds `main.rs`,
the pin assignments, the flash layout, and the few lines that connect each RP2040 driver to its trait.

`smartcoaster-bootloader-core` holds the button check at power-on and the loop that receives new firmware, for the same
reason. They work with any input pin, byte stream and flash. `smartcoaster-bootloader` gives them the button, the USB
connection, the flash partitions and the display.
`smartcoaster-bootloader-sim` gives it a flash in memory, and a serial port or pipe, so that the host tools can be tested
without a coaster.

`smartcoaster-sim` runs every task of the application on a computer, with a fake scale, clock chip, LED ring, display and
flash. Tests control it through a serial port, with the commands in section 4 of the
[verification plan](VERIFICATION_PLAN.md). It connects the tasks as `APP/main.rs` does, so keep the two in step.

`smartcoaster-on-target` runs tests on a real coaster, through a debug probe and USB (section 6 of the verification plan).
It shares the host's end of the test commands with `smartcoaster-sim`.

`smartcoaster-timer-tests` holds only tests. They run a task with the executor and the timer queue that the coaster uses.
The tests of the other crates use a simpler timer queue, which works without that executor. Cargo can build only one of
the two at a time, so test this crate with a command of its own.

### 3.2 Application modules

The modules are in `smartcoaster-core`. The last column shows what the application crate adds.

| Module | Responsibility | In `APP` |
|---|---|---|
| `application` | `ApplicationManager` owns the application state. `LedManager` chooses LED patterns. `WeighingManager` runs the scale and answers requests. | - |
| `drink_monitor` | Turns weight changes into consumption, rates and targets, and writes the consumption log. The sums are plain functions in `calculations`, which use no tasks, channels or clock. | - |
| `hmi` | Encoder and button input, the display manager and all screens. `Recorder` keeps a copy of the picture on the display, for tests. `ChangedRows` uses it to leave out rows that have not changed. | `DISPLAY_MIRROR`, which holds that copy |
| `led` | Draws LED animations and sends them to the LED ring. | `Ws2812Output`, which sends colours to the LED ring |
| `weight` | HX711 driver, noise reduction, tare and calibration. | - |
| `rtc` | Reads and sets the clock and shares the time. | - |
| `storage` | Flash access, settings, the consumption log and the error log. | The flash device `NV_STORAGE`, and where the log is in flash |
| `test_cli` | The commands that system tests use. Compiled only with the `test-cli` feature, which no released image has. | In the test image only: the USB serial port, the overrides of the input pins, and the heap and stack measurements. `hooks.rs` is where the test image joins in. In a release it does nothing |

The arrows show which modules use code from which others.

```mermaid
flowchart TD
    application --> hmi
    application --> drink_monitor
    application --> led
    application --> weight
    application --> storage
    hmi --> application
    hmi --> drink_monitor
    hmi --> rtc
    hmi --> storage
    rtc --> storage
    drink_monitor --> application
    drink_monitor --> hmi
    drink_monitor --> weight
    drink_monitor --> rtc
    drink_monitor --> storage
    led --> storage
    weight --> storage
    storage --> rtc
```

`application`, `hmi` and `drink_monitor` depend on each other. This is mostly because each owns message types
that the others use. For example, `MonitoringTargetPeriodOptions` is defined in a settings menu module but is also
used by the drink monitor and the LEDs. The lower modules (`led`, `weight`, `storage`, `rtc`) do not depend on
those three.

### 3.3 Key traits

Hardware and storage are reached through traits, which keeps most of the logic independent of the RP2040.

```mermaid
classDiagram
    class WeighingSystem {
        <<trait>>
        stabilize_measurements()
        tare()
        calibrate(mass)
        get_instantaneous_weight_grams()
        get_reading()
        discard_old_readings()
    }
    class AsyncStrainGaugeInterface {
        <<trait>>
        initialize()
        get_next_reading()
        get_adc_bit_count()
    }
    class SettingsAccessor {
        <<trait>>
        get_setting(id)
        save_setting(id, value)
    }
    class LedOutput {
        <<trait>>
        write(colours)
    }
    class DateTimeAccess {
        <<trait>>
        datetime()
        set_datetime(value)
    }
    class LedControl {
        <<trait>>
        set_mode(mode)
        set_brightness(value)
        led_update()
    }
    class StorageManager {
        <<trait>>
        save_key_value_pair()
        read_key_value_pair()
        write_log_data()
        get_log_items()
        clear_log_data()
    }
    class UiInputHandler {
        <<trait>>
        ui_input_handler(input, publisher)
    }
    class UiDrawer {
        <<trait>>
        draw(display)
    }

    WeighingSystem <|.. WeightScale : real scale
    WeighingSystem <|.. WeighingSystemOverChannel : proxy for other tasks
    AsyncStrainGaugeInterface <|.. Hx711Async
    WeightScale --> AsyncStrainGaugeInterface
    WeightScale --> SettingsAccessor
    WeighingManager --> WeighingSystem
    ApplicationManager --> WeighingSystem
    DrinkMonitoring --> WeighingSystem
    SettingsAccessor <|.. FlashSettingsAccessor
    LedControl <|.. LedController
    LedManager --> LedControl
    LedController --> SettingsAccessor
    LedController --> LedOutput
    LedOutput <|.. Ws2812Output
    RtcControl --> DateTimeAccess
    DateTimeAccess <|.. Ds323x
    StorageManager <|.. StorageManagerSequentialStorage
    UiInputHandler <|.. Screen
    UiDrawer <|.. Screen
    DisplayManager *-- Screen : one of each
```

`DateTimeAccess` comes from the `ds323x` crate. The button and encoder code takes any pin with the `embedded-hal` traits
`InputPin` and `Wait`, and `StorageManagerSequentialStorage` takes any flash device with the `NorFlash` trait.

`Screen` stands for the ten screen types, such as `MonitoringScreen` and `SettingMenu`; it is not a type in the
code. `WeighingSystem` has two implementations: the real scale, and a proxy that sends the same calls over
channels. Code that uses the scale does not need to know which it has.

## 4. Tasks and executors

The application uses [Embassy](https://embassy.dev/) and runs eight tasks on core 0. The test
image has three more, all with high priority: `command_task`, `usb_task` and `observer_task`. Two executors give two
priority levels.

```mermaid
flowchart TB
    subgraph hp["High priority: InterruptExecutor on SWI_IRQ_0, priority P2"]
        hmi_t["hmi_input_task"]
        led_t["led_task"]
        weigh_t["weighing_task"]
        rtc_t["rtc_task"]
    end
    subgraph lp["Low priority: thread-mode Executor"]
        sto_t["storage_task"]
        disp_t["display_task"]
        app_t["application_task"]
        drink_t["drink_monitor_task"]
    end
    hp -- "can interrupt" --> lp
```

| Task | Main object | Wakes on |
|---|---|---|
| `hmi_input_task` | `hmi_input_handler` | A new level on an encoder or button line. Each line is debounced separately for 4 ms |
| `led_task` | `LedManager` | Every 33 ms (about 30 Hz), application messages, drink monitor messages |
| `weighing_task` | `WeighingManager` | Every 250 ms, weight requests |
| `rtc_task` | `RtcControl` | Every 1 s |
| `storage_task` | `storage` functions | 200 ms after its last pass finished |
| `display_task` | `DisplayManager` | Every 200 ms, application messages, each clock update |
| `application_task` | `ApplicationManager` | Depends on the state: UI requests, input, drink monitor messages, weight events |
| `drink_monitor_task` | `DrinkMonitoring` | Weight changes, every 60 s, application messages, settings changes |

Things to know:

- **Tasks at the same level cooperate.** A task keeps the processor until it reaches an `.await` that has to wait.
- **The display blocks its level.** The SH1106 driver uses blocking I2C, and the other low-priority tasks wait during each
  frame. The bus runs at 400 kHz, the most that the display is made for. A whole frame takes about 30 ms (*measured*).
  There are at least 33 ms between frames. A redraw that falls due sooner is delayed until then, not dropped.
- **Only changed rows are sent.** The application leaves out each of the 8 rows that has not changed. One more row is sent
  with each redraw, in turn, so that a disturbed picture is repaired after 8 redraws. The bootloader sends whole frames.
- **A display that does not answer cannot stop the coaster.** A reset can leave the display holding the I2C data line low.
  Before the bootloader and the application set up I2C, they free the line with clock pulses. A write that has not finished
  after 50 ms is given up and logged. The code is `i2c_bus` in `smartcoaster-shared-utils`.
- **Nor can a clock chip that does not answer.** The application protects the clock's bus in the same way. The limit is
  3 ms, because a clock transfer blocks the high-priority tasks. If the line gets stuck later, the time stops until the
  clock chip lets go or the coaster restarts.
- **Flash work blocks both levels.** Flash is protected by a critical section, and erasing or programming turns
  interrupts off until it finishes.
- **Core 1 is unused.** The code can be split across cores with the `multicore` feature, but a `compile_error!`
  blocks it until [embassy issue 1634](https://github.com/embassy-rs/embassy/issues/1634) is resolved. The
  function `core1_main` runs on core 0 for now.

## 5. Communication between tasks

Tasks do not share data directly. They use broadcast channels (`PubSubChannel`), a `Watch` for the time, a
`Signal` for setting the clock, and mutex-protected stores.

**Tasks tell each other things only by messages.** A `Watch` or a `Signal` that carries one counts as a message. Do not add
a flag or an object that two tasks share, because it ties them together. The stores hold data to keep, and are not a way to
pass on events or state.

### 5.1 Overview

```mermaid
flowchart TB
    inp["hmi_input_task"]
    disp["display_task"]
    appm["application_task"]
    led["led_task"]
    drink["drink_monitor_task"]
    weigh["weighing_task"]
    rtc["rtc_task"]
    sto["storage_task"]

    inp -- "HMI_CHANNEL" --> appm
    disp -- "UI_ACTION_CHANNEL" --> appm
    appm -- "APP_CHANNEL" --> disp
    appm -- "APP_CHANNEL" --> led
    appm -- "APP_CHANNEL" --> drink
    drink -- "DRINK_MONITOR_CHANNEL" --> appm
    drink -- "DRINK_MONITOR_CHANNEL" --> led
    appm -- "WEIGHT_REQUEST_CHANNEL" --> weigh
    weigh -- "WEIGHT_CHANNEL" --> appm
    weigh -- "WEIGHT_CHANNEL" --> drink
    rtc -- "RTC_TIME_UPDATE" --> disp
    rtc -- "RTC_TIME_UPDATE" --> drink
    disp -- "RTC_SET_TIME" --> rtc
    sto -- "LOG_READ_CHANNEL" --> drink
```

Settings and log writes go through the shared stores in section 5.3, so they are not shown here.

`ApplicationManager` is the hub. Input goes to it first. It knows from the display manager's messages whether the display
is on, and decides whether input goes to the display, is used by the current state, or only turns the display on. It is
the only publisher on `APP_CHANNEL`, so there is one place that decides the application state.

### 5.2 Channels

| Channel | Message type | Depth | Publisher | Subscribers |
|---|---|---|---|---|
| `HMI_CHANNEL` | `HmiMessage` | 20 | Input task | Application manager |
| `UI_ACTION_CHANNEL` | `UiRequestMessage` | 20 | Display manager (all screens) | Application manager |
| `APP_CHANNEL` | `ApplicationMessage` | 20 | Application manager | Display, LEDs, drink monitor |
| `DRINK_MONITOR_CHANNEL` | `DrinkMonitoringUpdate` | 10 | Drink monitor | Application manager, LEDs |
| `WEIGHT_REQUEST_CHANNEL` | `WeightRequest` | 10 | Application manager (drink monitor also holds a publisher) | Weighing manager |
| `WEIGHT_CHANNEL` | `WeightEvents` | 10 | Weighing manager | Application manager, drink monitor |
| `SETTINGS_CHANNEL` | `SettingsMessage` | 10 | Settings store | Drink monitor |
| `LOG_READ_CHANNEL` | `HistoricalLogMessage` | 1 | Storage task | Drink monitor |
| `RTC_TIME_UPDATE` (`Watch`) | `NaiveDateTime` | Latest value | Clock task | Display, drink monitor, log accessor |
| `RTC_SET_TIME` (`Signal`) | `NaiveDateTime` | Latest value | Date and time screen | Clock task |

There are two ways to publish, and the difference matters:

| Call | When the channel is full |
|---|---|
| `publish(..).await` | Waits until **every** subscriber has read the oldest message. One subscriber that stops reading blocks the publisher. |
| `publish_immediate(..)` | Drops the oldest message. Slow subscribers see `Lagged(n)`. |

State changes, calibration steps and drink monitor updates use `publish`. Input, weights, settings changes and
most other data use `publish_immediate`.

The drink monitor therefore stops if a subscriber does not read its updates. The application manager reads them in every
state, next to the state functions in section 7.2, and passes them on with `publish_immediate`. It must not wait for
room in `APP_CHANNEL`, because the drink monitor may be the subscriber that has to make the room.

### 5.3 Shared stores

```mermaid
flowchart LR
    subgraph users["Any task"]
        fsa["FlashSettingsAccessor"]
        hla["HistoricalLogAccessor"]
    end
    subgraph stores["Static stores, each with a mutex"]
        ss["SETTINGS_STORE<br/>cache + one waiting value for each setting"]
        ls["LOG_STORE<br/>write queue (7)<br/>read queue (3)"]
        nv["NV_STORAGE<br/>sequential-storage"]
    end
    st["storage_task"]
    fl[("Flash")]

    fsa -- "read cache, queue save" --> ss
    hla -- "queue write, clear or read" --> ls
    st -- "process queues" --> ss
    st -- "process queues" --> ls
    ss --> nv
    ls --> nv
    nv --> fl
```

The accessors only touch the cache and queues. The storage task does all the flash work after start-up. The
numbers are usable queue slots; `heapless` queues hold one less than their declared size.

No task ever waits for `SETTINGS_STORE`. It is a blocking mutex, held for a moment with interrupts off, and never during
flash work. The storage task takes a change out, writes it, and then notes the result. Meanwhile, tasks read the new value.
`LOG_STORE` and `NV_STORAGE` are async mutexes, for which tasks can wait.

## 6. Memory and stored data

### 6.1 Flash layout

`memory_common.x` defines the layout and both `memory.x` files include it, so the bootloader and application
agree. `FLASH_SIZE` and the storage sizes are repeated as constants in the Rust code and must be changed together.
The storage sizes are in `CORE/storage/layout.rs`.

| Start | End | Size | Region |
|---|---|---|---|
| `0x10000000` | `0x10000100` | 256 B | `BOOT2`, RP2040 second-stage boot |
| `0x10000100` | `0x10010000` | 64 KB less 256 B | Bootloader |
| `0x10010000` | `0x10011000` | 4 KB | Bootloader state |
| `0x10011000` | `0x10211000` | 2 MB | Active partition: the running application |
| `0x10211000` | `0x10412000` | 2 MB + 4 KB | DFU partition: new or previous firmware |
| `0x10412000` | `0x10DF2000` | About 9.9 MB | Unused |
| `0x10DF2000` | `0x10DF6000` | 16 KB | Error log |
| `0x10DF6000` | `0x10FF6000` | 2 MB | Consumption log |
| `0x10FF6000` | `0x10FFE000` | 32 KB | Former consumption log. Its records are moved at the first start after an update |
| `0x10FFE000` | `0x11000000` | 8 KB | Settings |

The DFU partition is one 4 KB page larger than the active one because the swap method needs a spare page.
Settings and the logs are outside both firmware partitions, so an update does not change them.

RAM is 264 KB. The application has a 16 KB heap, set up at the start of `main`.

### 6.2 Settings

Settings are stored as key/value pairs with `sequential_storage::map`. All are loaded into a RAM cache at
start-up, and reads come from the cache. A missing setting reads as `None`, and each user of a setting supplies its
own default.

| Key | Setting | Type | Used by | If missing |
|---|---|---|---|---|
| 0 | `WeighingSystemTareOffset` | Float | Scale | 0 |
| 1 | `WeighingSystemCalibrationGradient` | Float | Scale | 0, so every weight reads as 0 until calibrated. The same if the calibration cannot be used (section 7.4) |
| 2 | `SystemLedBrightness` | u8 | LEDs | 128 |
| 3 | `SystemDisplayBrightness` | u8 | Display | 128 |
| 4 | `WeighingSystemBitsToDiscard` | u8 | Scale | Measured at the first reading |
| 5 | `MonitoringTargetType` | u8 | Drink monitor | 0, daily. Also used for a number that is not known |
| 6 | `MonitoringTargetDaily` | u32, ml | Drink monitor | 0 |
| 7 | `DisplayTimeoutMinutes` | u8 | Display | 30. Also used for a number that is not an option |
| 8 | `MonitoringDailyTargetTime` | Time | Drink monitor | 21:00 |
| 9 | `MonitoringTargetHourly` | u32, ml | Drink monitor | 0 |
| 10 | `MonitoringDisplayIndex` | u8 | Monitoring screen | 0, the first layout |
| 11 | `EmptyCoasterLimitGrams` | u32 | Drink monitor | 30 |

Keys and type tags are part of the stored format. Add new ones at the end and never renumber them.

Key 12 is in the same place, but is not a setting. It is 1 while the consumption log is being cleared, and 0 or missing
otherwise (section 6.3). Do not use this number for a setting.

### 6.3 Consumption log

The log is a `sequential_storage::queue`. When it is full, the oldest entries are erased. Each entry has 40 bytes of
data:

| Bytes | Content |
|---|---|
| 0-9 | Timestamp: year (2, little-endian), month, day, hour, minute, second, nanoseconds (3) |
| 10-14 | Hourly target (float) |
| 15-19 | Daily target (u32) |
| 20-21 | Target mode (u8) |
| 22-26 | Total for the day (float) |
| 27-34 | Daily target time |
| 35-39 | Consumption since the last entry (float) |

Each field after the timestamp starts with a one-byte type tag. Reading back uses only the timestamp, the total and the
last field. An entry that cannot be decoded, or whose total or consumption is not a finite number, is left out. A full
log holds 43,436 to 43,520 entries, which is about 30 days at one entry a minute.

The timestamp is the time that the total was worked out, not the time of writing. After a restart, the day's total is
restored from today's entries, oldest first. After each one it is the larger of the total so far plus the entry's
consumption, and the entry's own total. Drinks that have been erased from the log are therefore still counted. The first
entry after a restart has a total of 0, because it is written before the total is restored.

Reading a full log takes about 6 seconds. To read from a start time, the storage task looks at the first entry of each 4
KB sector, from the newest sector back, until one is before that time. It reads from there to the end, and lets other
tasks run after each 4 KB. The time of every entry is checked, because the clock can have been changed. The drink
monitor leaves out entries that are more than a day ahead of the clock, which come from a wrong date. Smaller
differences come from daylight saving time or another time zone. Clearing erases one sector at a time and leaves out
empty ones, because interrupts are off during an erase. A request to read the log during clearing gets only the entries
that have been logged since and wait to be written.

Clearing a full log takes about 25 seconds. A mark, key 12 in the settings area, is stored before the first sector is
erased and removed after the last. If the power is lost in between, the storage task finishes the clear at the next start,
before old entries are moved. Reads are answered in the same way in that time, unless there are old entries to move.

Firmware up to v2026.1.0 had a 32 KB log at `0x10FF6000`. At start-up, before any request for the log, the storage task
copies the entries it finds there to the end of the log, then erases them. If the power fails, the next start carries on.

### 6.4 Error log

Any task reports the start and end of an error to `ERROR_LOG`, which does not wait. It holds the newest 100 entries in RAM,
and the storage task writes the changed ones to flash after each pass over the other queues. The screen reads the RAM.

An entry has the kind of error, the first and last time, and how often it happened. The same error again within an hour
adds to its entry. The hour is measured with the processor's timer. The start and first end are stored at once. So is the
start of a repeat, if the flash says that the error has ended. Other changes are stored at most every 10 minutes.

In flash, entries are key/value pairs in `sequential_storage::map`. The key is the entry's number modulo 100, so a new entry
replaces the oldest. Key 100 holds the number of the newest entry that the user has cleared. The numbers of the kinds of
error are part of the stored format: add new ones at the end.

## 7. Application behaviour

### 7.1 Start-up

```mermaid
sequenceDiagram
    participant M as main
    participant HP as High-priority tasks
    participant ST as storage_task
    participant SS as SETTINGS_STORE
    participant DI as display_task
    participant AM as application_task
    participant DM as drink_monitor_task

    M->>M: Set up clocks and 16 KB heap
    M->>HP: Start input, LED, weighing and clock tasks
    HP->>SS: LED and weighing tasks wait for settings
    M->>ST: Start storage task
    M->>DI: Start display task
    M->>AM: Start application task
    M->>DM: Start drink monitor task
    ST->>ST: mark_booted() confirms the firmware
    ST->>ST: Open the storage partition
    ST->>SS: Load all settings into the cache
    ST->>ST: Load the error log
    Note over HP,DM: Tasks waiting for settings check every 200 ms
    SS-->>HP: Brightness, calibration
    SS-->>DI: Brightness, timeout, menu values
    AM->>AM: Publish Startup, then Monitoring
    DM->>DM: Wait for a stable weight
    SS-->>DM: Target mode, value and time
    DM->>ST: Read today's log entries
    ST-->>DM: Entries, then EndOfRead
    DM->>DM: Restore the day's total and last-hour figure
```

The order in which the low-priority tasks first run is not fixed. They are kept in step by waiting for settings,
not by start order.

### 7.2 Application states

`ApplicationManager` holds the state. Each state is an async function that runs until it returns the next state.
On entry it publishes `ApplicationStateUpdate`, which tells the display and LEDs what to show.

```mermaid
stateDiagram-v2
    [*] --> Startup
    Startup --> Monitoring
    Monitoring --> Settings: button
    Settings --> Monitoring: Exit

    Settings --> NumberEntry: Target
    Settings --> TimeEntry: Daily Target Time
    Settings --> ConfirmationScreen: Clear logged data,<br/>Clear Error Log or Update Mode
    Settings --> SetSystemDateTime: Set Date/Time
    Settings --> HeapStatus: Heap Status
    Settings --> ErrorLog: Error Log
    Settings --> AboutScreen: About
    Settings --> TestScreen: Test Mode
    Settings --> Calibration: Calibration

    NumberEntry --> Settings: Save or Cancel
    TimeEntry --> Settings: Save or Cancel
    ConfirmationScreen --> Settings: Yes or No
    SetSystemDateTime --> Settings: Save or Cancel
    HeapStatus --> Settings: button
    ErrorLog --> Settings: button
    AboutScreen --> Settings: button
    TestScreen --> Settings: release after 2 s hold
    Calibration --> Settings: complete

    Calibration --> ErrorScreen: scale error
    TestScreen --> ErrorScreen: scale error
    ErrorScreen --> [*]: restart needed
```

`ErrorScreen` is `ErrorScreenWithMessage` in the code. `DateTimeEntry` also exists but nothing uses it yet.

### 7.3 From input to screen

Screens never change the application state themselves. They ask for a change, and the application manager decides.
This example opens the settings menu.

```mermaid
sequenceDiagram
    actor U as User
    participant IN as hmi_input_task
    participant AM as ApplicationManager
    participant DI as DisplayManager
    participant SC as MonitoringScreen
    participant LE as LedManager

    U->>IN: Press button
    IN->>IN: Debounce for 4 ms
    IN->>AM: HMI_CHANNEL PushButtonPressed(true)
    AM->>DI: APP_CHANNEL HmiInput
    DI->>SC: UiInput ButtonPress
    SC->>AM: UI_ACTION_CHANNEL ChangeState(Settings)
    AM->>AM: Leave Monitoring, enter Settings
    par Same message to all subscribers
        AM->>DI: APP_CHANNEL ApplicationStateUpdate(Settings)
        DI->>DI: Draw settings menu
    and
        AM->>LE: APP_CHANNEL ApplicationStateUpdate(Settings)
        LE->>LE: Solid purple
    end
```

If `APP_CHANNEL` is full, the application manager discards the input rather than waiting.

While the display is off, input is not passed on. `DisplayManager` sends `DisplayIsOn` when the display turns off or on.
The first press or step after it turned off makes `ApplicationManager` send `WakeDisplay` instead, and the release of that
press is ignored. This happens before the state functions in section 7.2 get the input, so it holds in every state.

`DisplayManager` keeps one object for each screen and sends input to the one for the current state. Drink monitor updates
always go to the monitoring screen, so that it is up to date when the user returns to it. The display is redrawn after
each message or tick, at most once every 33 ms, and turned off when the timeout expires.

### 7.4 Weighing

`WeighingManager` publishes a reading every 250 ms, whether or not anything asked for one.

```mermaid
flowchart LR
    a["HX711<br/>24-bit signed value"] --> b["Drop noisy<br/>low-order bits"]
    b --> c["Subtract<br/>tare offset"]
    c --> d["Multiply by<br/>calibration gradient"]
    d --> e["Weight in grams<br/>on WEIGHT_CHANNEL"]
```

Calibration uses the request and reply channels:

```mermaid
sequenceDiagram
    actor U as User
    participant AM as ApplicationManager
    participant PX as WeighingSystemOverChannel
    participant WM as WeighingManager
    participant WS as WeightScale
    participant SS as SETTINGS_STORE

    Note over AM: Display asks for an empty coaster
    U->>AM: Button
    AM->>PX: stabilize_measurements()
    PX->>WM: WeightRequest Stabilisation
    WM->>WS: Take 20 readings, find noise level
    WM-->>PX: RequestCompleted
    AM->>PX: tare()
    PX->>WM: WeightRequest Tare
    WM->>WS: Average 20 readings
    WM-->>PX: RequestCompleted
    Note over AM: Display asks for the 500 g mass. Earlier input is discarded
    U->>AM: Button
    AM->>PX: calibrate(500)
    PX->>WM: WeightRequest CalibrationAtMass
    WM->>WS: Average 20 readings
    WS->>SS: Save bits to discard, tare offset and gradient
    WM-->>PX: RequestCompleted
    Note over AM: "Calibration complete" for 2 s, then Settings
```

- The tare offset and gradient are counted in steps of the lowest bit that is kept, so the three calibration values are
  only right together. A new calibration is used and saved only when all of it has been measured. If no bits to discard
  were saved before, they are saved as soon as they are measured.
- A calibration with more than 5 g for each step cannot be used, because the drink monitor looks for changes of 10 g. This
  is how a missing mass is found. The request then fails, and the old calibration is kept.
- Each of the three measurements leaves out readings that are far from the others. The scale gives a false one now and then.
- The saved values are checked at start-up. If they cannot be used, the scale counts as not calibrated. Firmware before
  [DR-0038](decisions/DR-0038-refuse-bad-calibration-measurements.md) could save numbers of bits such as 192. Only the
  lowest 5 bits of the number count, as they did in that firmware.
- The HX711 driver waits up to 1 s for a conversion, then returns an error. This is the only scale error that a coaster can
  report, because the pins of the RP2040 cannot fail. After an error, the next reading begins 250 ms later.
- Messages wait in `WEIGHT_CHANNEL` until they are read. A task that has not read for a while gets the last 10 first. So
  `WeighingSystemOverChannel` discards what is waiting before it sends a request, and test mode does so when it opens.
- A reply names the kind of request, and a request takes only a reply of its own kind. It ignores the failure of a regular
  reading. Replies do not say which task asked, so only one task at a time may make requests.
- `WEIGHT_CHANNEL` is a broadcast, so the drink monitor also sees a `RequestFailed` caused by calibration. It treats
  this as a scale error (section 7.5).

### 7.5 Drink monitoring

The drink monitor tells the difference between a vessel being placed and removed, and compares each placed weight
with the one before.

```mermaid
stateDiagram-v2
    [*] --> WaitingForActivity
    WaitingForActivity --> VesselPlaced: stable gain over 10 g
    WaitingForActivity --> VesselRemoved: stable loss over 10 g
    VesselPlaced --> VesselRemoved: stable loss over 10 g
    VesselRemoved --> VesselPlaced: stable gain over 10 g
    WaitingForActivity --> Error: scale error
    VesselPlaced --> Error: scale error
    VesselRemoved --> Error: scale error
    Error --> VesselPlaced: scale works, stable gain over 10 g,<br/>or loss over 10 g with a vessel on
    Error --> VesselRemoved: scale works, stable loss over 10 g,<br/>nothing on
```

A weight is stable when four readings in a row are within 5 g.

Between messages the drink monitor compares each reading with the one before. It keeps the last reading when a message
arrives, so a change at that moment is not missed.

A full `APP_CHANNEL` stops the button and encoder, so the drink monitor must read it at all times. Its task therefore runs
two loops side by side. One only reads the channel, and remembers two requests: to clear the log, and to send the figures
again because the monitoring screen has opened. The other does all the work, and may wait for the scale, the log or
another task. It carries out a request when it is next free. The same request twice counts once.

When the scale fails, the drink monitor sends the error once. It returns to its main loop and keeps trying the scale:

- Once the scale works, it waits for a stable weight and compares it with the last one. If the weight is over 10 g lower,
  but still over 10 g more than the empty coaster, the vessel was lifted and put back unseen. The loss counts as a drink.
  The empty coaster is the last weight up to a limit when a vessel was removed, or 0 g before that. More than the limit is
  a vessel that something was taken out of. The user sets the limit (`EmptyCoasterLimitGrams`).
- The error message asks the user to restart the coaster. It stays on the screen until a vessel is next moved, even if the
  scale works before that.
- It sends `ScaleWarning` when the scale fails, and again when a vessel is next placed with the scale working since the
  last stable weight. The status bar shows a warning icon in between.

```mermaid
sequenceDiagram
    actor U as User
    participant WM as WeighingManager
    participant DM as DrinkMonitoring
    participant LS as LOG_STORE
    participant AM as ApplicationManager
    participant LE as LedManager
    participant DI as DisplayManager

    U->>WM: Lift vessel
    WM->>DM: WeightUpdate, changed by more than 10 g
    DM->>DM: Wait for a stable weight
    DM->>AM: VesselRemoved
    AM->>DI: MonitoringUpdate
    U->>WM: Drink, then replace vessel
    WM->>DM: WeightUpdate, changed by more than 10 g
    DM->>DM: Wait for a stable weight
    DM->>AM: VesselPlaced
    DM->>DM: consumption = last placed weight - new weight, minimum 0
    DM->>AM: LastHourConsumptionRate
    DM->>DM: Recalculate targets and average rate
    DM->>AM: TargetConsumption, TargetRate, DayAverageHourlyConsumptionRate
    DM->>LS: Queue log entry
    DM->>AM: Consumption, TotalConsumed
    AM->>DI: Each one as MonitoringUpdate
    Note over DM,LE: LedManager gets the same updates directly<br/>and sets the LED colour from the rate and target
```

A refill makes the result negative, so it counts as 0. Weight is treated as volume: 1 g is 1 ml.

Every 60 seconds the drink monitor also recalculates the last-hour figure from the log, updates the targets and
rate, and writes a log entry. Every update, also one for a drink, first checks whether the date has changed. If it has,
the total is set to 0 and sent as `TotalConsumed`, before a drink is added or a target is worked out:

```mermaid
sequenceDiagram
    participant DM as DrinkMonitoring
    participant LS as LOG_STORE
    participant ST as storage_task
    participant FL as Flash

    DM->>LS: Queue read from one hour ago
    DM->>DM: Subscribe to LOG_READ_CHANNEL and wait
    Note over ST: Up to 200 ms later
    ST->>LS: Take the request
    ST->>FL: Find the sector with the start time, from the newest back
    loop Until there are no more entries
        ST->>FL: Read an entry
        ST->>DM: Record, one at a time (depth 1)
        DM->>DM: Add to last-hour total
    end
    ST->>DM: EndOfRead
    DM->>DM: Publish the new rate, targets and average
    DM->>LS: Queue log entry
    ST->>FL: Write entry on the next pass
```

The storage task cannot save settings or write to the log while it is sending entries.

At the start, the drink monitor waits for the log until the entries of older firmware have been moved, which can take 15
seconds. A request to clear the log, and changed settings, are dealt with when the wait is over.

How the target rate is set:

| Mode | Target rate |
|---|---|
| Daily | (daily target - total so far) / hours left until the target time. At least 1 hour is used, and the result is never below 0. |
| Hourly | The hourly target, compared with consumption over the last hour. |

### 7.6 Changing a setting

There are two ways a setting reaches the part of the code that uses it. **Use flow 2 for new settings.**

**Flow 1 (deprecated)** is used by LED brightness, display brightness and display timeout. The component that uses
the setting also saves it.

```mermaid
sequenceDiagram
    participant UI as SettingMenu
    participant AM as ApplicationManager
    participant CO as Component (LEDs or display)
    participant SS as SETTINGS_STORE

    UI->>AM: UI_ACTION_CHANNEL ChangeLedBrightness
    AM->>CO: APP_CHANNEL ApplicationDataUpdate(LedBrightness)
    CO->>CO: Apply value
    CO->>SS: save_setting()
```

**Flow 2** is used by the monitoring targets. The UI saves the setting, and the store tells anything that has
subscribed.

```mermaid
sequenceDiagram
    participant UI as Settings screen
    participant SS as SETTINGS_STORE
    participant DM as DrinkMonitoring
    participant ST as storage_task
    participant FL as Flash

    UI->>SS: save_setting(id, value)
    SS->>SS: Keep as the waiting value
    SS-->>DM: SETTINGS_CHANNEL Change(id, value)
    DM->>DM: Apply value, recalculate targets
    Note over ST: Up to 200 ms later
    ST->>SS: Save waiting values
    SS->>FL: Write key and value
    SS->>SS: Update cache
```

- `save_setting` returns before the value is in flash. Reading it back gives the new value straight away.
- There is one waiting value for each setting, and a newer one replaces it. A change is therefore never refused, however
  long the storage is busy. If a value cannot be written to flash, it is dropped and the saved one counts again.
- `SETTINGS_CHANNEL` drops its oldest message when it is full. The drink monitor can fall behind, for example while the
  weight is unsteady. It then reads all its settings again.

### 7.7 Setting the clock and clearing the log

```mermaid
sequenceDiagram
    participant UI as SetDateTimeScreen
    participant RT as rtc_task
    participant HW as DS3231
    participant RX as Display and drink monitor

    UI->>RT: RTC_SET_TIME signal
    Note over RT: On the next 1 s tick
    RT->>HW: Set date and time
    RT->>HW: Read date and time
    RT->>RX: RTC_TIME_UPDATE
```

```mermaid
sequenceDiagram
    participant UI as ConfirmationScreen
    participant AM as ApplicationManager
    participant DM as DrinkMonitoring
    participant ST as storage_task

    UI->>AM: ClearHistoricalConsumptionLog
    UI->>AM: ChangeState(Settings)
    AM->>DM: APP_CHANNEL ClearHistoricalConsumptionLog
    DM->>ST: Queue log clear
    DM->>DM: Set totals to 0 and publish them
    ST->>ST: Store the mark, erase the log area, remove the mark
```

### 7.8 LED patterns

| State | Pattern |
|---|---|
| Startup | Off |
| Monitoring | Rotating green, amber or fast red, depending on how far the last-hour rate is behind the target rate (limits: 50 and 200 ml/hour) |
| Settings | Solid purple |
| Calibration | Solid red, pulsing purple, then rotating green |
| About | Rainbow |
| Test mode | Red, green and blue chase |
| Error screen, and monitoring while it shows a scale error | Pulsing red |

Other states keep the last pattern. In the final hour before the daily target time, the amount left to drink is
used instead of the difference in rates.

Patterns are drawn 240 times a second. Light is worked out in 65,536 steps, with whole numbers only, because the task
shares its priority with the scale. The LEDs have only 256 steps, so quarters of a step are shown by dithering: an LED
switches between two neighbouring steps, in a pattern of at most four frames
([DR-0055](decisions/DR-0055-smoother-leds-at-low-brightness.md)).

## 8. Bootloader and firmware update

The bootloader is based on [embassy-boot](https://embassy.dev/book/#_bootloader). It keeps the running firmware and
an incoming image in separate partitions and swaps them, so a failed update can be undone.

### 8.1 Power-on

```mermaid
flowchart TD
    start(["Power on"]) --> state{"Stored<br/>state?"}
    state -- "DfuDetach" --> forget["Store Boot"] --> dfu
    state -- "Swap or Revert" --> prep
    state -- "Boot" --> btn{"Button<br/>pressed?"}
    btn -- "No" --> prep
    btn -- "Yes" --> hold{"Still held<br/>after 2 s?"}
    hold -- "No" --> prep
    hold -- "Yes" --> dfu["Update mode:<br/>receive firmware over USB"]
    dfu --> hash{"Image hash<br/>matches?"}
    hash -- "Yes" --> mark["Mark as updated"]
    hash -- "No" --> clear["Erase DFU partition,<br/>keep existing firmware"]
    mark --> prep
    clear --> prep
    prep["embassy-boot prepares<br/>the active partition"] --> what{"Swap or<br/>revert needed?"}
    what -- "New image" --> swap["Swap partitions"]
    what -- "Last swap not<br/>confirmed" --> revert["Swap back"]
    what -- "No" --> load
    swap --> load
    revert --> load
    load(["Start application"])
```

The new firmware is installed and started in the same boot, with no restart in between.

The menu option `Update Mode` stores `DfuDetach` and resets the coaster (section 8.2). The bootloader clears it before it
starts update mode, so the next start is a normal one. Bootloaders up to release v2026.1.0 do not clear it, and show nothing on
the screen in this case, so the application hides the option if the bootloader does not give its version.

Bootloaders up to release v2026.1.0 wait for ever if the display holds its data line low at a reset. Only turning the
power off and on helps. Newer ones free the line first (section 4).

### 8.2 Bootloader state

The state partition records what the bootloader must do on the next boot.

```mermaid
stateDiagram-v2
    [*] --> Boot
    Boot --> Swap: mark_updated() by the bootloader<br/>after a good download
    Swap --> Boot: mark_booted() by the application
    Swap --> Revert: restarted before mark_booted()
    Revert --> Boot: mark_booted() by the old application
    Boot --> DfuDetach: mark_dfu() by the application,<br/>for Update Mode in the menu
    DfuDetach --> Boot: mark_booted() by the bootloader<br/>as update mode starts
```

The application calls `mark_booted()` at the start of its storage task. This proves that the new firmware starts, not
that the display, scale or other parts work.

The storage task stores `DfuDetach`, after it has written everything that was waiting, and then resets the coaster. If it
cannot be stored, there is no reset.

### 8.3 Update protocol

The coaster appears as a USB serial device (CDC-ACM, VID `0x1209`, PID `0x4004`). The host starts the session, then
the device asks for each chunk in turn. There is never more than one chunk in progress, so no other flow control is
needed.

```mermaid
sequenceDiagram
    participant H as Host tool
    participant B as Bootloader
    participant F as DFU partition

    H->>B: Hello
    B->>H: HelloResp(mode, bootloader version, schema number)
    H->>H: Calculate Ascon-Hash256 of the image, and read its version
    H->>B: ReadyToDownload(size, image version, hash, schema number)
    opt Image larger than the active partition
        B->>H: Goodbye(ImageTooLarge), then wait for Hello
    end
    B->>H: ReadyToDownloadResponse(chunk size = 256)
    B->>H: ChunkReq(0)
    loop Until the whole image is received
        H->>B: ChunkResp(number, 256 bytes, CRC32)
        alt Correct number and CRC
            B->>B: Add to running hash
            B->>F: Write chunk
            B->>H: ChunkReq(next), unless finished
        else Wrong number or CRC
            B->>H: ChunkReq(same number)
        end
    end
    alt Hash matches
        B->>B: mark_updated() in the state partition
        B->>H: Goodbye(InstallingNewFirmware)
    else Hash does not match
        B->>F: Erase partition
        B->>H: Goodbye(DownloadHashMismatch)
    end
    B->>B: Swap if needed, then start the application
```

### 8.4 Message format

Every message is a two-byte big-endian length followed by that many bytes of
[CBOR](https://www.rfc-editor.org/rfc/rfc8949). The CBOR part is an array: `[variant, [fields]]`.

| Message | Direction | Variant | Fields | Total bytes |
|---|---|---|---|---|
| `Hello` | Host to device | General 0 | None | 6 |
| `HelloResp` | Device to host | General 1 | Mode, version, schema number | 13 to 28 |
| `ReadyToDownload` | Host to device | Bootloader 0 | Size, version, hash (32 bytes), schema number | About 50 to 95 |
| `ReadyToDownloadResponse` | Device to host | Bootloader 1 | Chunk size | 9 |
| `ChunkReq` | Device to host | Bootloader 2 | Chunk number | 7 or more |
| `ChunkResp` | Host to device | Bootloader 3 | Chunk number, data (256 bytes), CRC32 | About 270 to 540 |
| `Goodbye` | Device to host | Bootloader 4 | Reason | 9 |

- **Two groups share numbers.** `GeneralMessages` and `BootloaderMessages` both start at 0, so `Hello` and
  `ReadyToDownload` have the same variant number. The receiver knows which group to expect from its current state.
- **Byte arrays are encoded as lists of numbers.** Values of 24 and above take two bytes, so a chunk can take about
  twice its size on the wire.
- **The last chunk is padded with zeros.** The CRC32 (ISO-HDLC, little-endian) covers all 256 bytes. The image hash
  covers only the real image bytes.
- **Versions:** 0.0.0 means "not known". Bootloaders up to release v2026.1.0 send it, and the host sends it for an image
  that does not hold its version. Neither side acts on the version it receives. After the three numbers comes a suffix of
  up to 5 characters, such as `dev` or `rc1`. A full release leaves it out, and released bootloaders and tools ignore it.
- **Schema number:** says which update protocol the sender uses. A missing number means 1. An update goes on whatever the
  numbers are, and each side uses only what the other's number covers. If the coaster's number is higher than the host's,
  the host session reports an unknown or unexpected message as "newer bootloader".

  | Number | Used by | What it added |
  |---|---|---|
  | 1 | Releases v0.3.0 to v2026.1.0, which do not send it | |
  | 2 | Later ones | The schema number, the version suffix, `Goodbye(ImageTooLarge)`, and `Hello` at any time to start again |
- **Buffers:** 1024 bytes on the device and 4096 on the host.
- **`Hello` is always the same six bytes.** They cannot appear inside another message from the host. The bootloader looks
  for them at every byte, so it recognises a new session even if the last one stopped in the middle of a message.

The host finds the image's version in a block of 28 bytes that `memory.x` puts directly after the vector table, 192 bytes
from the start of the image. It holds the text `SmartCoaster ver`, then major, minor and patch as two bytes each, lowest
byte first, then the suffix in five bytes, filled up with zeros, then a zero byte. Its place and layout must not change,
because tools in use look for it there. The bootloader holds the same block after its own vector table, at `0x100001C0`. The
application reads it for the About screen.

### 8.5 Session states

Both ends use a small state machine. The host one is in `smartcoaster-host-core` and does no input or output itself.
The caller passes in received bytes and collects bytes to send, so the same code works in the command-line tool and
the browser.

```mermaid
stateDiagram-v2
    direction LR
    state "Host session" as host {
        [*] --> Start
        Start --> WaitingHelloResp: send Hello
        WaitingHelloResp --> WaitingReadyToDownloadResp: HelloResp, send ReadyToDownload
        WaitingReadyToDownloadResp --> ChunkTransfer: ReadyToDownloadResponse
        ChunkTransfer --> ChunkTransfer: ChunkReq, send ChunkResp
        ChunkTransfer --> Done: Goodbye(InstallingNewFirmware)
        Done --> [*]
    }
```

Any other `Goodbye` means that the bootloader rejected the image. The host session then gives an error, as it does for an
unexpected message, and both tools report that the update failed.

The host session also gives an error for an empty image or one over 2 MB, before it sends anything, for a chunk size of 0
or over 256, and for a chunk number past the end of the image. Its progress is the number of chunks sent, out of the image
size divided by the chunk size, rounded up.

What the coaster had still to send to an interrupted session arrives at the start of the next one. The host session skips
everything before `HelloResp`, and a second `HelloResp`. It does not measure time, but tells the caller how long the
coaster may be silent: 120 s after the last chunk, because a rejected image is erased first, and 10 s at any other time.

```mermaid
stateDiagram-v2
    direction LR
    state "Bootloader session" as device {
        [*] --> WaitingForHello
        WaitingForHello --> WaitingForReadyToDownload: Hello
        WaitingForReadyToDownload --> WaitingForChunk: ReadyToDownload, send ChunkReq
        WaitingForChunk --> WaitingForChunk: more chunks or retry
        WaitingForChunk --> DownloadFinished: last chunk
        WaitingForReadyToDownload --> WaitingForHello: image too large, send Goodbye
        WaitingForReadyToDownload --> WaitingForReadyToDownload: Hello
        WaitingForChunk --> WaitingForReadyToDownload: Hello
        DownloadFinished --> [*]: send Goodbye
    }
```

### 8.6 Bootloader tasks

| Task | Role |
|---|---|
| `main` | Checks the button, receives the firmware, runs `embassy-boot` and starts the application |
| `display_task` | Shows progress from `STATUS_CHANNEL` (depth 1) |
| `usb_task` | Runs the USB device; started only in update mode |

A hard fault in the bootloader resets the device.

## 9. Build and release

`cargo xtask` wraps the build, flash, run and attach commands for each target, and creates the `.bin` files that the
update tools send. `cargo xtask size` checks the built firmware against its flash limits and static RAM baseline.
`cargo xtask build test-image` builds the application with the test command interface, in a folder of its own, and
`cargo xtask test-code` checks that a release has none of it. The test image is never released.
`cargo xtask update-golden` rewrites the reference images of the screens. `cargo xtask coverage` checks that every
requirement that is built has a test. `cargo xtask check-version` checks the versions of the released parts.
`cargo xtask on-target` tests a real coaster. [RELEASE_PROCESS.md](RELEASE_PROCESS.md) describes the versions, and how to
make a release.

```mermaid
flowchart TD
    push["Push to main<br/>or pull request"] --> builds
    vtag["Tag such as v1.2.3"] --> builds
    wtag["Tag such as<br/>web-interface-v1.2.3"] --> builds

    subgraph builds["CI jobs, run every time"]
        st["static<br/>format, lint, dependencies"]
        ut["unit and component<br/>unit tests, screen images,<br/>firmware transfers"]
        sys["system<br/>command-line tool tests"]
        fw["build<br/>bootloader, application, test image,<br/>size check, test code check"]
        cli["build-loader-cli-multi<br/>Linux, Windows, macOS"]
        wasm["build-wasm<br/>web page + latest released firmware"]
        web["web<br/>tests of the built web page"]
        wasm --> web
    end

    st -- "v tag only" --> rel["release<br/>draft GitHub release"]
    ut -- "v tag only" --> rel
    sys -- "v tag only" --> rel
    web -- "v tag only" --> rel
    fw -- "v tag only" --> rel
    cli -- "v tag only" --> rel
    web -- "web tag only" --> pages["page-release<br/>pages-live branch"]
```

The web page includes a copy of the firmware from the latest published release at the time it is built. After
publishing a firmware release, push a new `web-interface-v` tag so that the page offers it.

For the About screen, the application records its version and git commit at build time with the `built` crate, the tags
on that commit with `git`, and the package version from `PACKAGE_VERSION`. The screen shows a tag only if it is the
release tag of that package version.

## 10. Common design rules

- **One owner for state.** Only `ApplicationManager` changes the application state. Screens send requests.
- **Choose the publish call deliberately.** Use `publish_immediate` for data that will be replaced by newer data. Use
  `publish` only when every message matters *and* every subscriber keeps reading in every state.
- **Read every subscription.** A subscriber that is created but not read will block any publisher that uses
  `publish`.
- **Keep flash work in the storage task.** Other tasks use the accessors.
- **Keep critical sections and blocking calls short,** particularly in high-priority tasks.
- **Never let two high-priority tasks wait for the same async mutex.** It remembers only one waiting task, so two wake each
  other in a loop until it is free. If a low-priority task holds it, that task never runs again, and the coaster hangs. Use
  a blocking mutex for what several tasks share.
- **Finish the display transfer before a planned reset.** Reset from a task at the same priority as the display task,
  because its writes block that level. A reset in the middle of a transfer can leave the display holding its data line
  low, and older bootloaders then do not start the application. The storage task is such a task. It makes the reset for
  update mode.
- **Errors:**
  - Scale errors during calibration and test mode show a message and need a restart. During monitoring they show a message,
    and monitoring carries on once the scale works.
  - Display, clock and storage errors are logged, and the device carries on.
  - Errors that the user may want to know about also go to the error log (section 6.4).
  - A panic in the application is reported over the debug probe and stops the device. No watchdog is started.
- **Logging** uses `defmt` over RTT. The level is set by `DEFMT_LOG` in `.cargo/config.toml` and can be set for each
  module. A value in the shell comes first, except in the firmware that `cargo xtask` builds to test a coaster, which
  always has level `info`. Code in `smartcoaster-core` logs through `CORE/logging.rs`, which is `defmt` on the coaster and the `log` crate
  on a computer.
- **Testing:** CI runs unit tests for `smartcoaster-core`, the messages, the host session and the shared drawing helpers.
  It runs each task of the application by itself with a virtual clock, and the display task also with the coaster's
  executor and timer queue. It stops the storage part-way
  through every flash write and erase. It also compares every
  screen, including those of the bootloader, with a reference image, and runs whole firmware transfers between the
  bootloader's download loop and the host session. The command-line tool, and the web page in a browser, are run against
  a simulated coaster in update mode. The whole application is run in another simulated coaster, for days of simulated
  use. The application and bootloader crates have no automated tests of their own yet.
  [VERIFICATION_PLAN.md](VERIFICATION_PLAN.md) describes the full plan.

## 11. How to extend the firmware

### Add a setting

1. Add an entry to `SettingsAccessorId` in `CORE/storage/settings/mod.rs`. For a number, add its limits to
   `get_numeric_properties`.
2. Add an entry with the **next free key** to `StoredSettings` in `CORE/storage/settings/settings_store.rs`, and to its
   `value()` function.
3. Map one to the other in `get_setting` and `save_setting` in `accessor.rs`, next to it.
4. Add it to the menu in `CORE/hmi/screens/settings_menu/mod.rs`. The UI limits the choices and turns them into stored
   values, such as High to 255.
5. Save it from the UI with `save_setting` (flow 2).
6. Where it is used, read it once at start-up with a default, then use `FlashSettingsMonitor` to receive changes. Raise
   `CHANNEL_SUBS` in `CORE/storage/settings/messaging.rs` if there are more than two subscribers.

### Add a screen

1. Create a type that implements `UiInputHandler` and `UiDrawer` in `CORE/hmi/screens`.
2. Add a state to `ApplicationState`.
3. Add the state to `ApplicationManager::run`, with a function that publishes the state and handles its messages.
4. Add the screen to `DisplayManager`, in the constructor, `update_now` and `route_ui_input`.
5. Choose an LED pattern in `LedManager`. The compiler will report this and the other `match` statements to update.
6. Add a menu item that requests `ChangeState`.
7. Add the screen to the `golden_` tests in `smartcoaster-core/tests`. Run `cargo xtask update-golden` and look at the new
   images.

### Add a monitoring layout

1. Implement `MonitoringScreenContent` in a new file in `CORE/hmi/screens/monitoring`.
2. Add it to `get_screen_layout` and increase `MAX_SCREENS`. The debug layout is at index 5, so move it up.
3. For new data, add an entry to `DrinkMonitoringUpdate` and a field to `MonitoringData`.
4. Raise the number of layouts in `golden_monitoring.rs`, and run `cargo xtask update-golden`.

### Change the update protocol

1. Change the types in `smartcoaster-messages`. Only add: new variants and fields get new numbers, and new fields are
   optional and go at the end. `Hello` keeps its bytes, and every released tool must still be able to read `HelloResp`.
   Raise the schema number by one if the other side can notice the change, and add it to the list in section 8.4.
2. Update both `firmware_download.rs` in `smartcoaster-bootloader-core` and `smartcoaster-host-core`, and the transfer
   tests that join them.
3. Remember that coasters keep their old bootloader. Updates over USB replace only the application, so host tools must
   still work with released bootloaders. The transfer tests check this with a copy of the released code.
