# DR-0006: Move hardware-independent application code to smartcoaster-core

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-29 |
| **Approved by** | Paul Hampson, 2026-12-29 |
| **Requirements** | None changed. Tests cover parts of WGH-03, WGH-04, TGT-02, SET-06 to SET-08, SET-12 and NVM-02 |
| **Related** | Verification plan, changes T1 and T3. Dependency reviews of [log](../dependency-review/log.md) and [critical-section](../dependency-review/critical-section.md) |

## Context

The application crate depends on `embassy-rp`, so none of its code can be built or tested on a computer. Most of it does
not need the RP2040. The verification plan asks for two changes first: move that code to a new crate (T1), and hide
`defmt` behind a small logging layer (T3), because `defmt` does not link on a computer.

What limits the choice:

- No coaster is available for this work, and the application has no tests. The change must be easy to check by reading.
- Replacing hardware types with traits is a separate change in the plan (T2). Some code has no hardware type of its own,
  but uses the settings or log stores, which are tied to the RP2040 flash type.
- What is stored in flash must not change.

## Decision

Add a library crate, `smartcoaster-core`, and move into it every module that does not depend on an RP2040 type, directly
or through another module. Keep the module names and the code. Do not start T2.

```mermaid
flowchart LR
    subgraph app["smartcoaster-application"]
        main["main.rs, pins, tasks"]
        drv["Drivers: encoder, button,<br/>LEDs, clock, flash"]
        wait["Waiting for T2: drink monitor,<br/>display manager, entry screens,<br/>settings and log stores"]
    end
    subgraph core["smartcoaster-core"]
        logic["State machine, LED patterns,<br/>scale, screens, menu, messages,<br/>stored data formats"]
        lg["logging"]
    end
    main --> drv
    main --> wait
    wait --> logic
    drv --> logic
    logic --> lg
    lg -- "coaster" --> defmt["defmt"]
    lg -- "computer" --> log["log"]
```

**1. What moves**

| Module | Moves to `smartcoaster-core` | Stays in the application, until T2 |
|---|---|---|
| `application` | All of it | - |
| `drink_monitor` | Messages, log record format, `MonitoringStateSubstates` | `DrinkMonitoring` |
| `hmi` | Messages, `Direction`, the `RotaryEncoder` trait, and all screens except those on the right | Debouncer, encoder and button code, `DisplayManager`, the number, time and date entry screens |
| `led` | `LedControl` trait and `LedArrayMode` | `LedController` |
| `weight` | All of it, including the HX711 driver, which uses only `embedded-hal` traits | - |
| `rtc` | Shared time signals and `RtcAccessor` | `RtcControl` |
| `storage` | Stored value and log formats, setting types and messages, `FlashSettingsMonitor`, `StorageManager` and its `sequential-storage` implementation | The flash type and its static, settings store and accessor, log manager and accessor |

`main.rs`, the build script and the memory map stay where they are.

**2. Edits to moved code** are limited to these:

- Paths in `use` lines, and `pub` where another crate now needs an item.
- `defmt` imports become imports from the logging layer.
- The About screen reads version details that the application's build script writes. It will be given them in a
  `BuildInfo` value instead, passed through `DisplayManager::new`. It shows the same text.
- One `#[expect(dead_code)]` is removed, because a library's public items are never reported as unused.

**3. Logging layer.** `smartcoaster-core/src/logging.rs` provides `trace!`, `debug!`, `info!`, `warn!`, `error!` and
`Debug2Format`. The choice depends on the build target, not on a Cargo feature, so it cannot be set wrongly:

- **On the coaster** they are re-exports of `defmt`. The messages and levels are the same as today.
- **On a computer** the macros call the `log` crate. `defmt` is not a dependency there.

Log calls are not rewritten. The computer version accepts the same format strings. Values print in Rust's debug format, so
text arguments appear in quotes.

**4. Lints.** The new crate's `[lints.clippy]` list holds only kinds that the application's list already allows, and only
those that the moved code needs. Kinds that the application no longer needs are removed from its list (OI-0006). The
compiler's `async_fn_in_trait` warning is allowed in the new crate, because our traits become public when they move.

**5. CI.** A new `unit-and-component` job runs `cargo test --package smartcoaster-core`. The `release` job also waits for
it. The existing lint steps cover the new crate for the computer and for `thumbv6m-none-eabi`.

**6. Dependencies.** The new crate uses versions already in `Cargo.lock`. `log` is new to this code, and
`critical-section` is a new direct entry for tests. Tests also turn on the `mock-driver` feature of `embassy-time`, as the
verification plan says.

A trial crate with these dependencies was built on a computer. A test ran an hour of a 60-second timer on the mock clock.

## Why this option

- Almost all of the change is files moving unedited. Git shows them as renames, so a reviewer sees only the lines that
  differ.
- No function, task, channel or stored format changes, which matters when nothing can be tried on a coaster.
- The parts that need new traits are left for a change that is only about them.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No risk | Nothing in the application can be tested in CI |
| Also make the storage code generic over the flash type now | `DrinkMonitoring` and `DisplayManager`, the most useful code to test, would move at once | It is part of T2. It changes how the stores are reached in about ten functions, and mixes real edits with moves |
| Move everything, with `embassy-rp` as an optional dependency | One move, no second step | Code would be full of conditional compilation, and the tied parts still could not be tested |
| Move only the calculations | Smallest change | The screens, state machine and scale would still have no tests |
| Choose the logger with a Cargo feature | Common in embedded crates | A build could have both or neither. The target already gives the answer |
| Re-export moved modules from the application under their old paths | Fewer edited `use` lines | Hides where the code is |

## Consequences

- `smartcoaster-core` builds and is tested on a computer. New logic belongs there unless it needs a driver.
- Module names in the debug log change from `smartcoaster_application::…` to `smartcoaster_core::…` for moved code.
  `DEFMT_LOG` filters for single modules must use the new names. The examples in `.cargo/config.toml` are updated.
- The application binary will not be identical, because crate names, log message numbers and code order change.
- CI takes longer. The icon crate is now also built for a computer. The first build of the trial crate took 6.6 minutes.
- Open branches that edit moved files will need to follow the renames.
- No change to stored data, the bootloader, the update protocol or anything the user sees.

## Benefits

- More than half of the application's code (about 6,000 of 10,200 lines) can be tested in CI without a coaster.
- The next steps, T2 and T4, can be made with tests in place.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Behaviour changes by accident during the move | Unlikely, serious | Moves are kept unedited. Compare flash and RAM size and the log messages before and after. Try the firmware on a coaster before the next release |
| Timing changes, because the compiler orders or inlines code differently | Unlikely, minor. All crates are still optimised together | Same coaster check |
| Stored settings or history are read wrongly | Very unlikely, serious | The format code is moved unedited, and tests fix the exact stored bytes |
| Code is split across two crates until T2 is done | Certain, minor | The architecture document lists what is where |

## Verification

The moved code cannot be tested where it is today, so the tests are written in the new crate first and seen to fail
because the code is not there. They are then run against the moved code. They describe today's behaviour, so none of them
should need a code change.

| Tests | Requirements | Plan ID |
|---|---|---|
| Counts to grams, tare, calibration, noise bits discarded, negative loads, values saved and restored | WGH-03, WGH-04 | UT-WGH, part |
| HX711 driver against a scripted pin: positive, negative and extreme 24-bit readings, on the mock clock | WGH-03 | UT-WGH, part |
| Round trip and exact bytes of every stored value type. Short, unknown and invalid data give an error | NVM-02 | UT-SET, part |
| Menu options for timeout and brightness convert to the value used. Limits of the two targets | TGT-02, SET-06 to SET-08 | UT-SET, part |
| Exact bytes of a drink log record, decoding it, and errors on short or corrupt data | NVM-02 | UT-LOG, part |
| The About screen draws the values it is given | SET-12 | UI-SET, part, without an image |
| Logging layer: level, text and numbers in hexadecimal | - | - |

Also checked: format, lint for both targets, `cargo deny`, both firmware builds, the size check, and the list of log
messages in the application before and after.

**Not tested:** nothing is run on a coaster. The state machine, LED patterns, screens other than About, weighing manager
and flash storage move without tests. The plan covers them later, as CT and UI tests.

## Changes to grounding documents

No requirement changes meaning or status. File paths, the crate description and the CI job are updated. `AGENTS.md` gains
the new test command. Applied after approval.

```diff
diff --git a/AGENTS.md b/AGENTS.md
--- a/AGENTS.md
+++ b/AGENTS.md
@@ -126,3 +126,3 @@ Dependencies already in use when this rule was added have not been reviewed.
 |---|---|
-| Test a crate that runs on a computer | `cargo test -p smartcoaster-messages` (also `smartcoaster-host-core`, `smartcoaster-shared-utils`) |
+| Test a crate that runs on a computer | `cargo test -p smartcoaster-core` (also `smartcoaster-messages`, `smartcoaster-host-core`, `smartcoaster-shared-utils`) |
 | Build the firmware | `cargo xtask build application` and `cargo xtask build bootloader` |
diff --git a/docs/ARCHITECTURE.md b/docs/ARCHITECTURE.md
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ -13,4 +13,4 @@ application, the bootloader, the shared crates and the host update tools.
 
-Paths are relative to the repository root. `APP` means `smartcoaster-application/src` and `BL` means
-`smartcoaster-bootloader/src`.
+Paths are relative to the repository root. `APP` means `smartcoaster-application/src`, `CORE` means
+`smartcoaster-core/src` and `BL` means `smartcoaster-bootloader/src`.
 
@@ -117,3 +117,4 @@ flowchart TD
     end
-    subgraph shared["Shared"]
+    subgraph shared["Shared: runs on both"]
+        appcore["smartcoaster-core<br/>application logic with no hardware types"]
         msgs["smartcoaster-messages<br/>update protocol"]
@@ -129,4 +130,6 @@ flowchart TD
 
+    app --> appcore
+    appcore --> utils
+    appcore --> menu
     app --> utils
-    app --> menu
     bl --> utils
@@ -143,13 +146,19 @@ message format if they are built from the same version.
 
+`smartcoaster-core` holds the application code that does not name a hardware type. It builds for the coaster and for a
+computer, so that it can be tested in CI. `smartcoaster-application` holds `main.rs`, the pin assignments, the drivers,
+and the code that still depends on them.
+
 ### 3.2 Application modules
 
-| Module | Responsibility |
-|---|---|
-| `application` | `ApplicationManager` owns the application state. `LedManager` chooses LED patterns. `WeighingManager` runs the scale and answers requests. |
-| `drink_monitor` | Turns weight changes into consumption, rates and targets, and writes the consumption log. |
-| `hmi` | Encoder and button input, the display manager and all screens. |
-| `led` | Draws LED animations and sends them to the LED ring. |
-| `weight` | HX711 driver, noise reduction, tare and calibration. |
-| `rtc` | Reads and sets the clock and shares the time. |
-| `storage` | Flash access, settings and the consumption log. |
+Most modules are split between the two crates, under the same module names.
+
+| Module | Responsibility | Still in `APP` |
+|---|---|---|
+| `application` | `ApplicationManager` owns the application state. `LedManager` chooses LED patterns. `WeighingManager` runs the scale and answers requests. | - |
+| `drink_monitor` | Turns weight changes into consumption, rates and targets, and writes the consumption log. | `DrinkMonitoring` |
+| `hmi` | Encoder and button input, the display manager and all screens. | Input drivers, `DisplayManager`, and the number, time and date entry screens |
+| `led` | Draws LED animations and sends them to the LED ring. | `LedController` |
+| `weight` | HX711 driver, noise reduction, tare and calibration. | - |
+| `rtc` | Reads and sets the clock and shares the time. | `RtcControl` |
+| `storage` | Flash access, settings and the consumption log. | The flash device, and the settings and log stores that use it |
 
@@ -956,2 +965,3 @@ flowchart TD
         st["static<br/>format, lint, dependencies"]
+        ut["unit-and-component<br/>tests of smartcoaster-core"]
         fw["build<br/>bootloader, application, size check"]
@@ -962,2 +972,3 @@ flowchart TD
     st -- "v tag only" --> rel["release<br/>draft GitHub release"]
+    ut -- "v tag only" --> rel
     fw -- "v tag only" --> rel
@@ -986,5 +997,6 @@ The application records its version, git commit and tag at build time with the `
 - **Logging** uses `defmt` over RTT. The level is set by `DEFMT_LOG` in `.cargo/config.toml` and can be set for each
-  module.
-- **Testing:** there are no real automated tests yet. [VERIFICATION_PLAN.md](VERIFICATION_PLAN.md) describes the
-  planned CI and on-target tests.
+  module. Code in `smartcoaster-core` logs through `CORE/logging.rs`, which is `defmt` on the coaster and the `log` crate
+  on a computer.
+- **Testing:** `smartcoaster-core` has unit tests, run in CI. [VERIFICATION_PLAN.md](VERIFICATION_PLAN.md) describes the
+  rest of the planned CI and on-target tests.
 
@@ -994,7 +1006,8 @@ The application records its version, git commit and tag at build time with the `
 
-1. Add an entry to `SettingsAccessorId` in `APP/storage/settings/mod.rs`. For a number, add its limits to
+1. Add an entry to `SettingsAccessorId` in `CORE/storage/settings/mod.rs`. For a number, add its limits to
    `get_numeric_properties`.
-2. Add an entry with the **next free key** to `StoredSettings` in `settings_store.rs`, and to its `value()` function.
-3. Map one to the other in `get_setting` and `save_setting` in `accessor.rs`.
-4. Add it to the menu in `APP/hmi/screens/settings_menu/mod.rs`. The UI limits the choices and turns them into stored
+2. Add an entry with the **next free key** to `StoredSettings` in `APP/storage/settings/settings_store.rs`, and to its
+   `value()` function.
+3. Map one to the other in `get_setting` and `save_setting` in `accessor.rs`, next to it.
+4. Add it to the menu in `CORE/hmi/screens/settings_menu/mod.rs`. The UI limits the choices and turns them into stored
    values, such as High to 255.
@@ -1002,3 +1015,3 @@ The application records its version, git commit and tag at build time with the `
 6. Where it is used, read it once at start-up with a default, then use `FlashSettingsMonitor` to receive changes. Raise
-   `CHANNEL_SUBS` in `settings/messaging.rs` if there are more than two subscribers.
+   `CHANNEL_SUBS` in `CORE/storage/settings/messaging.rs` if there are more than two subscribers.
 
@@ -1006,3 +1019,3 @@ The application records its version, git commit and tag at build time with the `
 
-1. Create a type that implements `UiInputHandler` and `UiDrawer` in `APP/hmi/screens`.
+1. Create a type that implements `UiInputHandler` and `UiDrawer` in `CORE/hmi/screens`.
 2. Add a state to `ApplicationState`.
@@ -1015,3 +1028,3 @@ The application records its version, git commit and tag at build time with the `
 
-1. Implement `MonitoringScreenContent` in a new file in `APP/hmi/screens/monitoring`.
+1. Implement `MonitoringScreenContent` in a new file in `CORE/hmi/screens/monitoring`.
 2. Add it to `get_screen_layout` and increase `MAX_SCREENS`. The debug layout is at index 5, so move it up.
diff --git a/docs/REQUIREMENTS.md b/docs/REQUIREMENTS.md
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
@@ -14,3 +14,4 @@ Requirements come from what the code does today, the ideas in [TASK NOTES.md](TA
 
-IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-application/src`, `BL` is `smartcoaster-bootloader/src`.
+IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-application/src`, `CORE` is
+`smartcoaster-core/src`, `BL` is `smartcoaster-bootloader/src`.
 
@@ -20,6 +21,6 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 |---|---|---|---|
-| WGH-01 | The device shall measure the weight on the coaster in grams at least 4 times per second. | Implemented | `APP/application/weighing_manager.rs` |
-| WGH-02 | The user shall be able to calibrate the scale through on-screen steps: empty the coaster, then place a 500 g mass. | Implemented | `APP/application/application_manager.rs` |
-| WGH-03 | Calibration shall measure the sensor noise and discard that many low-order bits from later readings. | Implemented | `APP/weight/weight.rs` |
-| WGH-04 | Calibration values shall survive a power cycle. | Implemented | `APP/weight/weight.rs` |
+| WGH-01 | The device shall measure the weight on the coaster in grams at least 4 times per second. | Implemented | `CORE/application/weighing_manager.rs` |
+| WGH-02 | The user shall be able to calibrate the scale through on-screen steps: empty the coaster, then place a 500 g mass. | Implemented | `CORE/application/application_manager.rs` |
+| WGH-03 | Calibration shall measure the sensor noise and discard that many low-order bits from later readings. | Implemented | `CORE/weight/weight.rs` |
+| WGH-04 | Calibration values shall survive a power cycle. | Implemented | `CORE/weight/weight.rs` |
 | WGH-05 | The device shall show an error message if a scale reading or calibration fails. | Implemented | `application_manager.rs`, `drink_monitoring.rs` |
@@ -53,4 +54,4 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 |---|---|---|---|
-| TGT-01 | The user shall be able to choose a daily or an hourly target. | Implemented | `APP/hmi/screens/settings_menu` |
-| TGT-02 | The daily target shall be settable from 0 to 10,000 ml, and the hourly target from 0 to 1,000 ml. | Implemented | `APP/storage/settings/mod.rs` |
+| TGT-01 | The user shall be able to choose a daily or an hourly target. | Implemented | `CORE/hmi/screens/settings_menu` |
+| TGT-02 | The daily target shall be settable from 0 to 10,000 ml, and the hourly target from 0 to 1,000 ml. | Implemented | `CORE/storage/settings/mod.rs` |
 | TGT-03 | The user shall be able to set the time by which the daily target should be reached. | Implemented | `settings_screens/set_time.rs` |
@@ -107,3 +108,3 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 |---|---|---|---|
-| LED-01 | While monitoring, the LED ring shall show how the last-hour rate compares with the target rate: green down to 50 ml/hour below, amber from 50 to 200 below, and red, moving faster, beyond 200 below. | Implemented | `APP/application/led_manager.rs`. In the final hour before the target time, the remaining amount is used instead. |
+| LED-01 | While monitoring, the LED ring shall show how the last-hour rate compares with the target rate: green down to 50 ml/hour below, amber from 50 to 200 below, and red, moving faster, beyond 200 below. | Implemented | `CORE/application/led_manager.rs`. In the final hour before the target time, the remaining amount is used instead. |
 | LED-02 | The LEDs shall have distinct patterns for settings, calibration steps, test mode, About and errors. | Implemented | `led_manager.rs` |
@@ -184,3 +185,3 @@ IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-applica
 | SYS-07 | The menu library shall provide a builder that handles menus starting with a section heading. | Planned | `simple-embedded-graphics-menu/TODO.md`. A workaround is in place. |
-| SYS-08 | Consumption calculations shall have automated tests, run in CI. | Planned | Review. The only two tests in the repository are placeholders. |
+| SYS-08 | Consumption calculations shall have automated tests, run in CI. | Planned | Review. No consumption calculation has a test yet. |
 | SYS-09 | A test build shall provide a command interface over USB serial to operate the inputs, inject weights and faults, and read the device state. | Planned | [Verification plan](VERIFICATION_PLAN.md), section 4 |
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -68,6 +68,8 @@ Three decisions shape the plan:
 - CI builds the bootloader, application, command-line tool and web page, and runs the L0 static checks except ST-4 and
-  ST-6. It runs no product tests.
-- The only two tests in the repository are placeholders.
-- `smartcoaster-messages`, `smartcoaster-host-core` and `smartcoaster-shared-utils` already build and run tests on a
-  computer. The application and bootloader crates do not, because they depend on `embassy-rp`.
+  ST-6. The `unit and component` job runs the first unit tests, in `smartcoaster-core`. They cover parts of UT-WGH, UT-SET
+  and UT-LOG.
+- T1 and T3 (section 2) are done. The code that needs T2 is still in the application crate, and moves to
+  `smartcoaster-core` with it.
+- `smartcoaster-core`, `smartcoaster-messages`, `smartcoaster-host-core` and `smartcoaster-shared-utils` build and run
+  tests on a computer. The application and bootloader crates do not, because they depend on `embassy-rp`.
 
```
