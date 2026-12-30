# DR-0008: Replace hardware types with traits in the application logic

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Requirements** | None changed. Tests cover parts of the requirements listed under *Verification* |
| **Related** | Verification plan, change T2. Follows [DR-0006](DR-0006-smartcoaster-core-crate.md) |

## Context

DR-0006 moved the code that does not need the RP2040 to `smartcoaster-core`, where it can be tested on a computer. About
3,500 lines stayed behind: the drink monitor, the display manager, three entry screens, the settings and log stores, the
LED animations, the clock task, and the button and encoder code. These name an RP2040 type, or use code that does. The
verification plan asks for those types to be replaced with traits (T2).

What limits the choice:

- No coaster is available for this work, so the change must be easy to check by reading.
- Behaviour, timing, log messages and stored data must stay the same.
- Most of the code reaches the settings and the log through `static` stores. The flash type is hidden inside them.

## Decision

Make this code generic over traits, and move it to `smartcoaster-core` under the same module names. The application
crate keeps `main.rs`, the pins, the flash layout and thin links to the drivers.

```mermaid
flowchart LR
    subgraph app["smartcoaster-application"]
        main["main.rs: pins, tasks"]
        nv["NV_STORAGE<br/>RP2040 flash"]
        ws["Ws2812Output"]
    end
    subgraph core["smartcoaster-core"]
        inp["Button and encoder"]
        rtc["RtcControl"]
        led["LedController"]
        sto["Settings and log stores"]
        dm["DrinkMonitoring<br/>DisplayManager<br/>entry screens"]
    end
    main -- "InputPin + Wait" --> inp
    main -- "DateTimeAccess" --> rtc
    ws -- "LedOutput" --> led
    nv -- "StorageManager" --> sto
    dm -- "SettingsAccessor" --> sto
```

**1. Traits**

| Today | Becomes | Notes |
|---|---|---|
| `embassy_rp::gpio::Input` in `Debouncer`, both encoder types and `hmi_input_handler` | Any pin with `InputPin` and `Wait`, whose error type is `Infallible` | RP2040 pins cannot fail, so no error handling is added. The RP2040 versions of these traits only call the functions used today. `embedded_hal::digital::PinState` replaces the RP2040 `Level`, and prints the same text in the log |
| `Ds323x` on `I2C1` in `RtcControl` | Any `DateTimeAccess` | This trait already comes with the `ds323x` crate, and is the one the code calls today. The one DS3231-only call, which sets up its interrupt pin, moves to `rtc_task` in `main.rs`, just before `RtcControl::new` |
| `PioWs2812` in `LedController` | A new trait, `LedOutput<N>`, with `async fn write(&mut self, colours: &[RGB8; N])` | `Ws2812Output` in the application implements it by calling the driver |
| RP2040 flash in the settings and log stores | Any `StorageManager` | See part 2 |
| `sh1106` display in `DisplayManager` | No change | Already generic |

**2. Storage.** `SETTINGS_STORE` and `LOG_STORE` hold only a cache and queues, so they move as they are. `NV_STORAGE`
holds the flash, so it stays in the application. Code that uses the flash is given a reference to it:

- `initialise_settings`, `process_save_queue` and `process_log_queues` take it as an argument.
- `FlashSettingsAccessor::new` takes it too. Reading a setting still waits for the storage lock first, as it does today,
  so the order in which tasks wait for each other does not change.
- `HistoricalLogAccessor::new` takes the log's `StoredLogConfig`. `DrinkMonitoring::new` is given the accessor. The
  flash addresses stay in the application.

**3. Settings.** The drink monitor and the entry screens create a `FlashSettingsAccessor` or name it as a type. They
will take any `SettingsAccessor`. The entry screens get a reference in `new`, as the settings menu does today.

**4. Other edits to moved code**

- `use` paths, `pub`, and the logging layer in place of `defmt`.
- `x.round()` becomes `F32Ext::round(x)`, so that tests use the same maths as the coaster.
- Three kinds of `clippy` finding are not allowed in the new crate: `clone_on_copy`, `collapsible_if` and
  `needless_range_loop`. They are fixed in the moved code. Kinds that the application no longer needs leave its list
  (OI-0006).
- The module names in the comments of `.cargo/config.toml` are updated.

**5. Dependencies.** `sh1106` and `strum` become direct dependencies of `smartcoaster-core`, at the versions the
application uses today. Dependencies that the application no longer uses are removed from it. The tests also use
`embedded-storage-async`, which is there already. `Cargo.lock` gains no package.

## Why this option

- Most of the traits exist, and the RP2040 drivers implement them. Only `LedOutput` is new.
- The type is chosen when the firmware is built, so there is no cost at run time.
- All the application logic can then be tested on a computer, which T4 and the component tests need.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No risk | The drink monitor, the most important code to test, stays untestable. SYS-08 cannot be met |
| Add our own `Clock` trait, as the verification plan says | Our own names and errors | `DateTimeAccess` is the same two functions, and is already implemented by the driver |
| `write(&[RGB8])`, as the verification plan says | Simpler signature | The driver needs an array of exactly 12. A slice needs a length check that can fail at run time. The array is checked when building |
| Put the settings and log stores inside one object and pass it to every task | No `static` stores, so tests could run side by side | Changes how every task reaches its data. Too much to check by reading, without a coaster |
| Wait only for the settings store when reading a setting | `FlashSettingsAccessor` would need no reference to the flash | A read could then finish while the storage task is still reading the log. Probably harmless, but it changes timing |
| Use `dyn` traits | Fewer type parameters | `async` functions in traits cannot be called through `dyn` without allocating memory |
| Make the traits first and move the code in a later change | Two smaller changes | The code cannot be tested until it moves, so the first change would have no tests |

## Consequences

- `smartcoaster-core` holds all the application logic. The application crate holds the hardware set-up only.
- Module names in the debug log change from `smartcoaster_application::…` to `smartcoaster_core::…` for moved code, so
  `DEFMT_LOG` filters for single modules must change.
- The application binary will not be identical, because names, message numbers and code order change.
- Open branches that edit moved files will need to follow the renames.
- No change to stored data, the bootloader, the update protocol or anything the user sees.

## Benefits

- The drink monitor, settings, log, clock, input and LED code can be tested in CI.
- T4 can split the consumption calculations with tests already in place.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Behaviour changes by accident | Unlikely, serious | Edits are limited to those listed. Tests describe today's behaviour. Compare flash and RAM size and the log messages before and after. Try the firmware on a coaster before the next release |
| Stored settings or history are read wrongly | Very unlikely, serious | Keys and formats are moved unedited. Tests check every settings key and the bytes of a log record |
| Input timing changes, because the pin functions are called through a trait | Very unlikely, minor | The trait functions only call the same RP2040 functions. Try the encoder on a coaster |
| The moved code has bugs that the new tests find | Likely, minor | They are not fixed here. Tests are marked as the verification plan says, and you are asked before an issue is created |

## Verification

The code cannot be tested where it is today. The tests are written in `smartcoaster-core` first and seen to fail because
the code is not there. They are then run against the moved code. Each test is also seen to fail when the behaviour it
checks is broken on purpose.

| Tests | Requirements | Plan ID |
|---|---|---|
| Debouncer: clean and bouncing edges. Encoder: both directions from both resting positions. Input task: messages sent for press, release and turn | SET-01 | CT-HMI, part |
| Clock task on a fake clock: publishes once per second, sets the time, keeps going after a read error | TIM-01, TIM-02 | CT-RTC |
| LED controller on a fake LED ring: colours sent for each pattern, brightness applied, saved and restored | SET-08, LED-02 | CT-LED, part |
| Settings on a fake flash: each setting survives a restart under the same key, an unset value reads as none, a change is announced | NVM-01 | CT-STO, part |
| Log on a fake flash: exact bytes of a record, read from a given time, clear, oldest dropped when full | NVM-02, SET-10 | CT-STO, part |
| Drink monitor with a fake scale: place, drink and refill; total restored at start; target changes; log cleared | MON-02 to MON-04, TGT-05, SET-10 | CT-MON, part |
| Entry screens: the value entered is saved to the right setting, and Cancel saves nothing | TGT-02, TGT-03, TIM-02 | UI-SET, part, without images |
| Display manager on a fake display: stored brightness is sent, a screen is drawn, and it goes blank after the timeout | SET-06, SET-07 | - |

The fake flash follows the verification plan: real sector size, and it rejects writes to flash that has not been erased.
Failing part-way through an operation is left for the rest of CT-STO.

Some of this code uses `static` stores. The verification plan says to add `cargo nextest` for that. Instead, each test
program that uses one holds a single test, because `cargo test` already starts a process for each program. This avoids a
new tool for now.

Also checked: format, lint for both targets, `cargo deny`, both firmware builds, the size check, and the list of log
messages before and after.

**Not tested:** nothing is run on a coaster. The links to the drivers in `main.rs` are checked only by building. Power
loss during a flash operation, the look of the screens and the state machine are not covered.

## Changes to grounding documents

No requirement changes meaning or status. File paths and descriptions are updated, and the verification plan records
what T2 used. Applied after approval.

```diff
diff --git a/docs/ARCHITECTURE.md b/docs/ARCHITECTURE.md
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ -147,5 +147,5 @@ message format if they are built from the same version.
 
-`smartcoaster-core` holds the application code that does not name a hardware type. It builds for the coaster and for a
-computer, so that it can be tested in CI. `smartcoaster-application` holds `main.rs`, the pin assignments, the drivers,
-and the code that still depends on them.
+`smartcoaster-core` holds all the application logic. It names no RP2040 type, and reaches the hardware through traits. It
+builds for the coaster and for a computer, so that it can be tested in CI. `smartcoaster-application` holds `main.rs`,
+the pin assignments, the flash layout, and the few lines that connect each RP2040 driver to its trait.
 
@@ -153,13 +153,13 @@ and the code that still depends on them.
 
-Most modules are split between the two crates, under the same module names.
+The modules are in `smartcoaster-core`. The last column shows what the application crate adds.
 
-| Module | Responsibility | Still in `APP` |
+| Module | Responsibility | In `APP` |
 |---|---|---|
 | `application` | `ApplicationManager` owns the application state. `LedManager` chooses LED patterns. `WeighingManager` runs the scale and answers requests. | - |
-| `drink_monitor` | Turns weight changes into consumption, rates and targets, and writes the consumption log. | `DrinkMonitoring` |
-| `hmi` | Encoder and button input, the display manager and all screens. | Input drivers, `DisplayManager`, and the number, time and date entry screens |
-| `led` | Draws LED animations and sends them to the LED ring. | `LedController` |
+| `drink_monitor` | Turns weight changes into consumption, rates and targets, and writes the consumption log. | - |
+| `hmi` | Encoder and button input, the display manager and all screens. | - |
+| `led` | Draws LED animations and sends them to the LED ring. | `Ws2812Output`, which sends colours to the LED ring |
 | `weight` | HX711 driver, noise reduction, tare and calibration. | - |
-| `rtc` | Reads and sets the clock and shares the time. | `RtcControl` |
-| `storage` | Flash access, settings and the consumption log. | The flash device, and the settings and log stores that use it |
+| `rtc` | Reads and sets the clock and shares the time. | - |
+| `storage` | Flash access, settings and the consumption log. | The flash device `NV_STORAGE`, and where the log is in flash |
 
@@ -218,2 +218,11 @@ classDiagram
     }
+    class LedOutput {
+        <<trait>>
+        write(colours)
+    }
+    class DateTimeAccess {
+        <<trait>>
+        datetime()
+        set_datetime(value)
+    }
     class LedControl {
@@ -253,2 +262,7 @@ classDiagram
     LedController --> SettingsAccessor
+    LedController --> LedOutput
+    LedOutput <|.. Ws2812Output
+    RtcControl --> DateTimeAccess
+    DateTimeAccess <|.. Ds323x
+    FlashSettingsAccessor --> StorageManager
     StorageManager <|.. StorageManagerSequentialStorage
@@ -259,2 +273,5 @@ classDiagram
 
+`DateTimeAccess` comes from the `ds323x` crate. The button and encoder code takes any pin with the `embedded-hal` traits
+`InputPin` and `Wait`, and `StorageManagerSequentialStorage` takes any flash device with the `NorFlash` trait.
+
 `Screen` stands for the ten screen types, such as `MonitoringScreen` and `SettingMenu`; it is not a type in the
@@ -1010,3 +1027,3 @@ The application records its version, git commit and tag at build time with the `
    `get_numeric_properties`.
-2. Add an entry with the **next free key** to `StoredSettings` in `APP/storage/settings/settings_store.rs`, and to its
+2. Add an entry with the **next free key** to `StoredSettings` in `CORE/storage/settings/settings_store.rs`, and to its
    `value()` function.
diff --git a/docs/REQUIREMENTS.md b/docs/REQUIREMENTS.md
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
@@ -34,3 +34,3 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 |---|---|---|---|
-| MON-01 | After power-up the device shall wait for a weight change of more than 10 g before showing monitoring data. | Implemented | `APP/drink_monitor/drink_monitoring.rs` |
+| MON-01 | After power-up the device shall wait for a weight change of more than 10 g before showing monitoring data. | Implemented | `CORE/drink_monitor/drink_monitoring.rs` |
 | MON-02 | The device shall treat a stable weight change of more than 10 g as a vessel being placed or removed. A weight is stable when 4 consecutive readings are within 5 g. | Implemented | `drink_monitoring.rs` |
@@ -89,3 +89,3 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 |---|---|---|---|
-| SET-01 | All functions shall be usable with one rotary encoder and its push button, with both debounced. | Implemented | `APP/hmi/inputs.rs` |
+| SET-01 | All functions shall be usable with one rotary encoder and its push button, with both debounced. | Implemented | `CORE/hmi/inputs.rs` |
 | SET-02 | Pressing the button on the monitoring screen shall open the settings menu. | Implemented | `monitoring/mod.rs` |
@@ -125,3 +125,3 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 |---|---|---|---|
-| TIM-01 | The device shall keep the date and time in a DS3231 real-time clock. | Implemented | `APP/rtc` |
+| TIM-01 | The device shall keep the date and time in a DS3231 real-time clock. | Implemented | `CORE/rtc` |
 | TIM-02 | The user shall be able to set the date and time. | Implemented | `settings_screens/set_date_time.rs` |
@@ -137,3 +137,3 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 |---|---|---|---|
-| NVM-01 | User settings shall survive a power cycle. | Implemented | `APP/storage/settings` |
+| NVM-01 | User settings shall survive a power cycle. | Implemented | `CORE/storage/settings` |
 | NVM-02 | Settings and history shall survive a firmware update. | Implemented | `memory_common.x`: kept in flash outside the firmware partitions |
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -68,5 +68,5 @@ Three decisions shape the plan:
 - CI builds the bootloader, application, command-line tool and web page, and runs the L0 static checks except ST-4 and
-  ST-6. The `unit and component` job runs UT-MSG, UT-HOST and UT-UTIL, and parts of UT-WGH, UT-SET and UT-LOG.
-- T1 and T3 (section 2) are done. The code that needs T2 is still in the application crate, and moves to
-  `smartcoaster-core` with it.
+  ST-6. The `unit and component` job runs UT-MSG, UT-HOST and UT-UTIL, and parts of UT-WGH, UT-SET, UT-LOG, CT-HMI,
+  CT-RTC, CT-LED, CT-STO, CT-MON and UI-SET (without images).
+- T1 to T3 (section 2) are done. All the application logic is in `smartcoaster-core`.
 - `smartcoaster-core`, `smartcoaster-messages`, `smartcoaster-host-core` and `smartcoaster-shared-utils` build and run
@@ -86,11 +86,11 @@ Three decisions shape the plan:
 
-Hardware types to abstract in T2:
+Hardware types that T2 replaced:
 
-| Today | Used by | Replace with |
+| Before | Used by | Replaced with |
 |---|---|---|
 | `embassy_rp::gpio::Input` | `Debouncer`, rotary encoder | `embedded-hal` `InputPin` and `embedded-hal-async` `Wait`, as the HX711 driver already does |
-| `Ds323x` on `I2C1` | `RtcControl` | A small `Clock` trait: get and set date and time |
-| `embassy_rp::flash::Flash` | Storage manager type aliases | A type parameter. `StorageManagerSequentialStorage` is already generic over `NorFlash` |
-| `PioWs2812` | `LedController` | A `write(&[RGB8])` trait |
-| `sh1106` over I2C | `DisplayManager` | Nothing to do. It is already generic over `DisplayInterface` |
+| `Ds323x` on `I2C1` | `RtcControl` | The `DateTimeAccess` trait of the `ds323x` crate: get and set date and time |
+| `embassy_rp::flash::Flash` | Storage manager type aliases, settings and log stores | A type parameter. `StorageManagerSequentialStorage` was already generic over `NorFlash` |
+| `PioWs2812` | `LedController` | `LedOutput`, a trait with `write(&[RGB8; N])` |
+| `sh1106` over I2C | `DisplayManager` | Nothing. It was already generic over `DisplayInterface` |
 
@@ -104,4 +104,4 @@ settings can be faked without further change.
 - **One process per test:** the application's channels and stores are `static`. Run tests with `cargo nextest`, which
-  starts a process for each test, so no state leaks between them. The first unit tests do not use that code, so they run
-  with `cargo test`. `cargo nextest` is added with the first tests that need it.
+  starts a process for each test, so no state leaks between them. Until `cargo nextest` is added, each test program in
+  `tests/` that uses a `static` holds one test, because `cargo test` starts a process for each program.
 - **Flash model:** a RAM-backed `NorFlash` with the real page and sector sizes. It rejects writes to flash that has not
```
