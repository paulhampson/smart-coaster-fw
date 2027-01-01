# Smart Coaster Requirements

Baseline: `smart-coaster-fw` at `fcaa84b`, application 0.3.1, bootloader 0.4.0.

Requirements come from what the code does today, the ideas in [TASK NOTES.md](TASK%20NOTES.md) (TN), additions agreed when this document was reviewed (Review), and
an interview about the [roadmap](ROADMAP.md), which says what is built in which order.

| Status | Meaning |
|---|---|
| Implemented | Present in the code. Judged by reading the source, not by testing on a device. |
| Partial | Some of it works, or a defect stops it being fully met. The note says what is missing. |
| Planned | Agreed or in the task notes, not yet built. |
| Proposed | A possible feature, not yet decided. Includes task notes marked `?`. |
| Deferred | Listed in the task notes as de-prioritised, or replaced by another requirement. The note says which. |

IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-application/src`, `CORE` is
`smartcoaster-core/src`, `BL` is `smartcoaster-bootloader/src`.

## 1. Weighing and calibration (WGH)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| WGH-01 | The device shall measure the weight on the coaster in grams at least 4 times per second. | Implemented | `CORE/application/weighing_manager.rs` |
| WGH-02 | The user shall be able to calibrate the scale through on-screen steps: empty the coaster, then place a 500 g mass. | Implemented | `CORE/application/application_manager.rs` |
| WGH-03 | Calibration shall measure the sensor noise and discard that many low-order bits from later readings. | Implemented | `CORE/weight/weight.rs` |
| WGH-04 | Calibration values shall survive a power cycle. | Implemented | `CORE/weight/weight.rs` |
| WGH-05 | The device shall show an error message if a scale reading or calibration fails. | Implemented | `CORE/weight/interface/hx711async.rs`, `CORE/weight/messaging.rs`, `drink_monitoring.rs`, `application_manager.rs` |
| WGH-06 | The device shall recover from a scale error without a restart. | Planned | While monitoring, drinks are counted again once the scale works, but the message still asks for a restart and stays until a vessel is moved. After an error in calibration or test mode, the user must restart the device. |
| WGH-07 | Calibration shall not change the consumption total. | Planned | Review. Today, swapping a heavier vessel for the 500 g mass can be counted as a drink. |
| WGH-08 | The user shall be able to cancel calibration. | Planned | Review. Once started, it can only be completed or powered off. |
| WGH-09 | The device shall offer a scale mode that shows the live weight. Drinks shall not be counted in it, and the next vessel after it shall count as a new one. | Planned | [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| WGH-10 | In scale mode, the user shall be able to set the reading to zero, and to choose grams, ounces or millilitres. | Planned | [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| WGH-11 | In scale mode, the user shall be able to start, stop and reset a timer that is shown beside the weight. | Planned | [DR-0066](decisions/DR-0066-feature-roadmap.md) |

## 2. Drink monitoring (MON)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| MON-01 | After power-up the device shall wait for a weight change of more than 10 g before showing monitoring data. | Implemented | `CORE/drink_monitor/drink_monitoring.rs` |
| MON-02 | The device shall treat a stable weight change of more than 10 g as a vessel being placed or removed. A weight is stable when 4 consecutive readings are within 5 g. | Implemented | `drink_monitoring.rs` |
| MON-03 | When a vessel is placed, the device shall count the weight lost since the last placement as consumption, at 1 g = 1 ml. | Implemented | `drink_monitoring.rs` |
| MON-04 | A weight gain between placements shall be treated as a refill and not change consumption. | Implemented | `drink_monitoring.rs` |
| MON-05 | The device shall keep a total for the current day and reset it at midnight. | Implemented | `drink_monitoring.rs`. The reset comes with the first update after midnight, within 60 s. |
| MON-06 | The device shall calculate the day's average rate (ml/hour since midnight), using at least 1 hour as the divisor. | Implemented | `drink_monitoring.rs` |
| MON-07 | The device shall calculate consumption over the last hour, updating it on each drink and recalculating it every 60 s. | Implemented | TN still lists this as open, but the code does it. |
| MON-08 | Today's total and the last-hour figure shall be restored after a power cycle. | Implemented | `drink_monitoring.rs`. Each log record holds the day's total, so drinks that are no longer in the log still count. |
| MON-09 | Monitoring shall continue while the user is in the settings menu. | Implemented | `CORE/application/application_manager.rs` |
| MON-10 | The user shall be able to add to or subtract from today's total, starting from the monitoring screen. The total shall not go below 0. | Planned | TN: Monitoring functionality. [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| MON-11 | When a drink is larger than the large-drink threshold, the device shall ask whether the vessel was changed before it counts the drink. If the user says yes, it shall not be counted. If the user says no, or does not answer within a time limit, it shall be counted. | Planned | TN: Application logic. [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| MON-12 | The user shall be able to set the large-drink threshold, or turn the question off. | Planned | TN: Settings menu. [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| MON-13 | After the vessel has been absent for a set time, the device shall treat the next one as a new vessel, and not count the difference in weight as a drink. | Planned | TN: Application logic. [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| MON-14 | The user shall be able to set the time in MON-13, or turn it off. | Planned | TN: "Settable timeout?". [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| MON-15 | The user shall be able to reset current consumption so that they are back on target. | Deferred | TN: Settings menu. Replaced by TGT-10 ([DR-0066](decisions/DR-0066-feature-roadmap.md)). |
| MON-16 | The device shall be able to learn the large-drink threshold from the user's history. | Proposed | [DR-0066](decisions/DR-0066-feature-roadmap.md) |

## 3. Targets (TGT)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| TGT-01 | The user shall be able to choose a daily or an hourly target. | Implemented | `CORE/hmi/screens/settings_menu` |
| TGT-02 | The daily target shall be settable from 0 to 10,000 ml, and the hourly target from 0 to 1,000 ml. | Implemented | `CORE/storage/settings/mod.rs` |
| TGT-03 | The user shall be able to set the time by which the daily target should be reached. Until it is set, it shall be 21:00. | Implemented | `settings_screens/set_time.rs`, `CORE/storage/settings/mod.rs` |
| TGT-04 | In daily mode, the required hourly rate shall be the remaining target divided by the hours left, with a minimum of 1 hour. The minimum also applies from the target time until midnight. | Implemented | `drink_monitoring.rs` |
| TGT-05 | Changing the target type, value or time shall take effect without a restart. | Implemented | `drink_monitoring.rs` |
| TGT-06 | In hourly mode, the target shall apply to consumption over the last hour only, not to an average across the day. | Implemented | `drink_monitoring.rs`, `led_manager.rs`. Meaning confirmed in review. |
| TGT-07 | The user shall be able to set whether the target is a minimum or a maximum. | Planned | TN: Settings menu |
| TGT-08 | The user shall be able to choose when the day starts: at midnight, at a set time for rates only, or at a set time for rates and the daily reset. | Planned | TN: "Day start? / end". [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| TGT-09 | The device shall show how many days in a row the daily target was met, or hours in a row in hourly mode. | Planned | Review: possible future feature. [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| TGT-10 | The user shall be able to change the daily target for the current day only. The device shall suggest a target based on the hours left. The usual target shall return the next day. | Planned | [DR-0066](decisions/DR-0066-feature-roadmap.md) |

## 4. Display (DSP)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| DSP-01 | The monitoring screen shall show the date and time in a top status bar. | Implemented | `monitoring/top_status_bar.rs` |
| DSP-02 | The user shall be able to switch between monitoring screens by turning the encoder. | Implemented | `monitoring/mod.rs` |
| DSP-03 | One screen shall show the day's average rate and total. | Implemented | `monitoring_screen_1.rs` |
| DSP-04 | One screen shall show the day's average rate and total against their targets. | Implemented | `monitoring_screen_2.rs` |
| DSP-05 | One screen shall show the last-hour rate and day's total against their targets. | Implemented | `monitoring_screen_3.rs` |
| DSP-06 | One screen shall show how much to drink to stay on track. | Implemented | `monitoring_screen_4.rs` |
| DSP-07 | One screen shall show how much to drink to stay on track, with a progress bar towards the daily target. | Implemented | `monitoring_screen_5.rs`. The bar has no defined meaning in hourly mode. |
| DSP-08 | The selected monitoring screen shall be restored after a power cycle. | Implemented | `monitoring/mod.rs` |
| DSP-09 | Screens 1-4 shall show whether a vessel is on the coaster. | Implemented | `monitoring_screen_1.rs` to `_4.rs` |
| DSP-10 | The display shall turn off after a settable period of inactivity and turn on again on user input. | Partial | Input does not turn it on again during calibration or on a full-screen error. |
| DSP-11 | When the daily target is reached, the device shall celebrate once a day. The user shall be able to choose the screen and LEDs for a short time, the screen only, an LED pattern until midnight, or nothing. | Planned | TN: Monitoring functionality. [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| DSP-12 | A screen shall show progress against the target "flight path". | Planned | TN: Display ideas |
| DSP-13 | A screen shall show consumption rate over the last N hours as a bar graph. | Planned | TN: Display ideas |
| DSP-14 | The top status bar shall include a cup status icon. | Planned | TN: Display ideas |
| DSP-15 | The device shall show the total of each of the last 7 or 28 days as a bar graph, with the target. | Planned | TN: Historical log. [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| DSP-16 | The user shall be able to build custom screens from standard widgets on the web page, and send them to the device. | Planned | TN: Monitoring functionality. [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| DSP-17 | The top status bar shall show a warning icon from when the scale fails until a vessel is next placed with the scale working. | Implemented | `monitoring/top_status_bar.rs`, `drink_monitoring.rs` |
| DSP-18 | The screen shall show the effect of an input within 200 ms, unless a history read or flash write is in progress. | Implemented | `CORE/hmi/display.rs`, `display_bus.rs` in `smartcoaster-shared-utils` |
| DSP-19 | While the screen is on, a disturbed picture shall be corrected within 2 s, unless a history read or flash write is in progress. | Implemented | `CORE/hmi/changed_rows.rs` |

## 5. Settings and controls (SET)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| SET-01 | All functions shall be usable with one rotary encoder and its push button, with both debounced. | Partial | `CORE/hmi/inputs.rs`. A press or release can be lost if the encoder moves within 4 ms of it. See [#58](https://github.com/paulhampson/smart-coaster-fw/issues/58). A spike, or part of a step, counts as a whole encoder step. See [#59](https://github.com/paulhampson/smart-coaster-fw/issues/59). |
| SET-02 | Pressing the button on the monitoring screen shall open the settings menu. | Implemented | `monitoring/mod.rs` |
| SET-03 | The settings menu shall group options under Drink Monitoring, Device & System, and About. | Implemented | `settings_menu/mod.rs` |
| SET-04 | Every turn of the encoder in a menu shall move the highlight to the next selectable item. | Implemented | `settings_menu/mod.rs`, menu library |
| SET-05 | Opening the settings menu shall start at the first item. | Implemented | `CORE/hmi/display.rs` |
| SET-06 | The user shall be able to set display brightness to low, medium or high. | Implemented | `settings_menu/display_options.rs` |
| SET-07 | The user shall be able to set the display timeout to 5, 10, 15, 30 or 60 minutes. | Implemented | `settings_menu/display_options.rs` |
| SET-08 | The user shall be able to set LED brightness to off, low, medium, high or max. | Implemented | `settings_menu/led_brightness_options.rs` |
| SET-09 | Number, time and date screens shall let the user edit each field or digit, then save or cancel. | Implemented | `settings_screens/set_*.rs` |
| SET-10 | The user shall be able to clear the consumption history after confirming; the default choice shall be "No". | Implemented | `settings_screens/confirmation.rs` |
| SET-11 | Clearing the history shall need a long press, with a bar that fills to show progress. | Planned | TN: Settings menu. Would replace the Yes/No screen in SET-10. |
| SET-12 | The About screen shall show the version of the package, of the application and of the installed bootloader, and the commit, release tag, licence and repository address. | Implemented | `settings_screens/about.rs`. The version of bootloaders up to release v2026.1.0 is not known. |
| SET-13 | The device shall leave the settings menu after a period of inactivity. | Planned | TN: Settings menu |
| SET-14 | The user shall be able to restore factory settings. | Planned | TN: Sys config, NVM |
| SET-15 | The user shall be able to set the most weight that counts as an empty coaster after a scale error, from 10 to 999 g. | Implemented | `CORE/storage/settings/mod.rs`, `settings_screens/set_number.rs` |
| SET-16 | Holding the button on the monitoring screen shall open the settings menu. The screen shall show progress while the button is held. | Planned | [DR-0066](decisions/DR-0066-feature-roadmap.md) |

## 6. LEDs (LED)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| LED-01 | While monitoring, the LED ring shall show how the last-hour rate compares with the target rate: green down to 50 ml/hour below, amber from 50 to 200 below, and red, moving faster, beyond 200 below. | Implemented | `CORE/application/led_manager.rs`. In the final hour before the target time, the remaining amount is used instead. While a scale error is shown, the error pattern of LED-02 is used. |
| LED-02 | The LEDs shall have distinct patterns for settings, calibration steps, test mode, About and errors. | Implemented | `led_manager.rs` |
| LED-03 | LED animations shall update 240 times per second. | Implemented | `led_manager.rs` |
| LED-04 | The LEDs shall remind the user when a set time has passed since the last drink. The user shall be able to choose: never, always, or only when behind target; whether a drink, a drink or a press, or time ends it; and the snooze and alert times. | Planned | TN: Feature list. [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| LED-05 | When the vessel is missing, the LEDs shall become more vigorous in steps, at times that the user can set. | Planned | TN: Behaviours when vessel is missing. [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| LED-06 | The user shall be able to set an LED inactivity timeout. | Deferred | TN: Settings menu. Replaced by TIM-08 ([DR-0066](decisions/DR-0066-feature-roadmap.md)). |
| LED-07 | The user shall be able to turn the missing-vessel indication on or off. | Planned | TN: Settings menu |
| LED-08 | The user shall be able to turn the outside-target indication on or off. | Planned | TN: Settings menu |
| LED-09 | The user shall be able to choose LED patterns without motion. | Planned | TN: Settings menu |
| LED-10 | The user shall be able to set the thresholds in LED-01. | Planned | TN: Settings menu |
| LED-11 | The user shall be able to choose the colours in LED-01. | Planned | TN: "colour selection?". [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| LED-12 | The LEDs shall change smoothly between states. | Planned | TN: low priority |
| LED-13 | When several LED signals are due at once, the device shall show the one that comes first in a fixed order of priority. | Planned | [DR-0066](decisions/DR-0066-feature-roadmap.md) |

## 7. Time (TIM)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| TIM-01 | The device shall keep the date and time in a DS3231 real-time clock. | Implemented | `CORE/rtc` |
| TIM-02 | The user shall be able to set the date and time. | Implemented | `settings_screens/set_date_time.rs` |
| TIM-03 | The user shall be able to set the time zone as an offset from UTC. | Planned | TN: Timezones, Sys config. [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| TIM-04 | The device shall adjust for daylight saving time by a rule that the user chooses: none, EU or US. | Planned | TN: Timezones. [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| TIM-05 | The user shall be able to choose the time display format. | Planned | TN: Timezones |
| TIM-06 | The device shall offer a visual alarm. | Proposed | TN: Feature list |
| TIM-07 | The device shall offer a Pomodoro mode with work and break times that the user can set. The LEDs shall show the time left, and each break shall prompt a drink. Drinks shall still be counted. | Planned | TN: Feature list. [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| TIM-08 | The user shall be able to set a daily quiet time, or none. During it, the progress LEDs, reminders and display shall be off. Input shall turn on the display. | Planned | [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| TIM-09 | The device shall accept a full time zone specification string over USB, and use it in place of TIM-03 and TIM-04. | Planned | [DR-0066](decisions/DR-0066-feature-roadmap.md) |

## 8. Storage and data (NVM)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| NVM-01 | User settings shall survive a power cycle. | Implemented | `CORE/storage/settings` |
| NVM-02 | Settings and history shall survive a firmware update. | Implemented | `memory_common.x`: kept in flash outside the firmware partitions |
| NVM-03 | The device shall log consumption, targets and totals with a timestamp at least every 60 s and on every drink. | Implemented | `drink_monitoring.rs` |
| NVM-04 | The log shall hold at least the last 28 days. When it is full, the oldest entries shall be overwritten. | Implemented | `historical/log_config.rs`. Capacity is 2 MB, which is 28 days at one entry a minute and 100 more a day. |
| NVM-05 | Reading the log shall not interrupt the LEDs or user input. | Implemented | `main.rs`: higher-priority tasks |
| NVM-06 | Log read requests shall be handled when they arrive rather than by polling. | Planned | TN: Bugs. Polled every 200 ms today. |
| NVM-07 | The history log shall have its own partition object. | Planned | TN: Historical log |
| NVM-08 | The device shall keep a log of scale, clock, display and storage errors that survives a power cycle and a firmware update. It shall hold at least the last 100. The user shall be able to read it on the coaster, and to clear it after confirming; the default choice shall be "No". | Implemented | `CORE/storage/error_log`, `settings_screens/error_log.rs` |
| NVM-09 | The device shall show storage status in the system settings. | Planned | TN: Sys config |
| NVM-10 | The user shall be able to transfer the consumption history over USB. | Planned | TN: Historical log. Confirmed as planned in review. |
| NVM-11 | The device shall stream live consumption data over USB to a local web page. | Planned | TN: Feature list. Confirmed as planned in review. |
| NVM-12 | The device shall store a summary of each day, with the total and the target, for longer than the log in NVM-04. | Planned | [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| NVM-13 | The device shall let a computer read and change the settings, and set the clock, over USB. | Planned | [DR-0066](decisions/DR-0066-feature-roadmap.md) |

## 9. Bootloader and firmware update (BOOT)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| BOOT-01 | Holding the encoder button for 2 s at power-on shall start update mode; releasing it early shall start the application. | Implemented | `button_check.rs` in `smartcoaster-bootloader-core`. The bootloader of release v2026.1.0 needs about 4.6 s. |
| BOOT-02 | The display shall show update progress: hold prompt, waiting, chunks transferred, installing. | Implemented | `BL/display.rs`, `bootloader_screens.rs` in `smartcoaster-shared-utils` |
| BOOT-03 | In update mode the device shall appear as a USB serial device and accept firmware over it. | Implemented | `BL/usb/firmware_downloader.rs`, `firmware_download.rs` in `smartcoaster-bootloader-core` |
| BOOT-04 | Each 256-byte chunk shall be checked with a CRC32 and requested again if it is wrong. | Implemented | `firmware_download.rs` |
| BOOT-05 | The whole image shall be checked with Ascon-Hash256 before it is installed; on a mismatch the existing firmware shall be kept. | Implemented | `firmware_download.rs` |
| BOOT-06 | If new firmware does not confirm that it started, the next boot shall restore the previous version. | Implemented | `embassy-boot`; `main.rs` calls `mark_booted` |
| BOOT-07 | The bootloader and host shall exchange real version numbers, with any suffix such as `dev` or `rc1`: the bootloader its own, and the host that of the firmware image. | Implemented | Bootloaders and images up to release v2026.1.0 give 0.0.0, which means "not known". |
| BOOT-08 | Each device shall report a unique USB serial number. | Planned | `TODO` in `firmware_downloader.rs`; fixed at `12345678`. |
| BOOT-09 | The user shall be able to start update mode from the settings menu, after confirming; the default choice shall be "No". If nothing is installed, turning the power off and on shall start the application. | Implemented | `settings_menu/mod.rs`, `start_mode.rs` in `smartcoaster-bootloader-core`. Not offered on coasters with a bootloader from release v2026.1.0 or earlier. |
| BOOT-10 | The bootloader shall reject an image that is too large before the transfer starts. | Implemented | `firmware_download.rs`. Bootloaders up to release v2026.1.0 do not. |
| BOOT-11 | After any reset, the device shall start the application or update mode, and the application shall keep working, even if the display does not answer or holds its data line low. | Implemented | `display_bus.rs` in `smartcoaster-shared-utils`. Bootloaders up to release v2026.1.0 can still stop until the power is turned off. |
| BOOT-12 | In update mode, the bootloader shall start a new transfer whenever a host tool starts a session, even if an earlier transfer was interrupted. | Implemented | `firmware_download.rs`. Bootloaders up to release v2026.1.0 must be turned off and on first. |
| BOOT-13 | The bootloader and host shall tell each other the schema number of the update protocol that they use. Each shall complete an update with any released version of the other. | Implemented | `smartcoaster-messages/src`, `firmware_download.rs`, `smartcoaster-host-core/src`. Bootloaders and tools up to release v2026.1.0 send no number, which means 1. |

## 10. Host update tools (HOST)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| HOST-01 | A command-line tool for Linux, Windows and macOS shall send a firmware file to the device and show progress. | Implemented | `firmware-loader-cli/src`, `smartcoaster-host-core/src` |
| HOST-02 | The command-line tool shall let the user choose the serial port and log level. | Implemented | `firmware-loader-cli/src` |
| HOST-03 | A web page shall update the device through Web Serial, using the latest release or a local file. | Implemented | `web-interface/index.html` |
| HOST-04 | The host tools shall report whether the device accepted the firmware. | Implemented | `firmware-loader-cli/src`, `web-interface/index.html` |
| HOST-05 | The web page shall show its own version and the latest firmware version. | Implemented | `index.html`, `rust.yml` |
| HOST-06 | The host tools shall refuse a firmware file that is too large for the device, before sending anything. | Implemented | `smartcoaster-host-core/src` |
| HOST-07 | The host tools shall stop with a message that says what to do when the device does not answer. | Implemented | `smartcoaster-host-core/src`, `firmware-loader-cli/src`, `web-interface/index.html` |
| HOST-08 | If the device uses a newer update protocol and sends a message that the host tool does not know, the tool shall say that a newer tool is needed. | Implemented | `smartcoaster-host-core/src`, `firmware-loader-cli/src` |
| HOST-09 | The web page shall let the user read and change the settings, and set the clock from the computer. | Planned | [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| HOST-10 | The web page shall show live consumption and the stored history as charts, and let the user save the history as a file. | Planned | [DR-0066](decisions/DR-0066-feature-roadmap.md) |
| HOST-11 | A program for Linux, Windows and macOS shall publish the live data to an MQTT broker, so that Home Assistant finds the coaster by itself. | Planned | [DR-0066](decisions/DR-0066-feature-roadmap.md) |

## 11. System, diagnostics and build (SYS)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| SYS-01 | The firmware shall run on PCB revision 1: RP2040, 16 MB flash, SH1106 display, 12 WS2812 LEDs, HX711 and DS3231. | Implemented | `APP/main.rs` |
| SYS-02 | Test mode shall show encoder, button, weight and clock readings and cycle the LEDs; holding the button for 2 s shall exit. | Implemented | `settings_screens/test_mode.rs` |
| SYS-03 | The device shall show heap usage in the system settings. | Implemented | `settings_screens/heap_status.rs` |
| SYS-04 | LED, input, weighing and clock tasks shall run at higher priority than display, storage and monitoring tasks. | Implemented | `main.rs`. Single core; multicore is blocked by embassy issue 1634. |
| SYS-05 | CI shall build the bootloader, application, command-line tool and web page for every push to `main` and every pull request. | Implemented | `.github/workflows/rust.yml` |
| SYS-06 | A `v*` tag shall create a draft release, marked as a pre-release if the version has a suffix, and a `web-interface-v*` tag shall publish the web page. | Implemented | `rust.yml` |
| SYS-07 | The menu library shall provide a builder that handles menus starting with a section heading. | Planned | `simple-embedded-graphics-menu/TODO.md`. The library handles such menus, but has no builder. |
| SYS-08 | Consumption calculations shall have automated tests, run in CI. | Implemented | `CORE/drink_monitor/calculations.rs`, tested in `smartcoaster-core/tests/drink_calculations.rs` |
| SYS-09 | A test build shall provide a command interface over USB serial to operate the inputs, inject weights and faults, and read the device state. | Implemented | `CORE/test_cli`, `APP/test_cli`. [Verification plan](VERIFICATION_PLAN.md), section 4 |
| SYS-10 | The image shown on the display shall be readable by automated tests, over USB serial in the test build and over SWD in any build. | Implemented | `CORE/hmi/display_recorder.rs`. [Verification plan](VERIFICATION_PLAN.md), section 5 |
| SYS-11 | Release builds shall not include the test command interface. | Implemented | Checked in CI by `cargo xtask test-code`. [Verification plan](VERIFICATION_PLAN.md), ST-4 |
| SYS-12 | A firmware release shall be published only if CI accepts a report showing that the on-target tests passed on the files being released. | Planned | [Verification plan](VERIFICATION_PLAN.md), section 8 |
| SYS-13 | A firmware release shall have a package version that is the same as its tag. The application, bootloader and command-line tool shall each have a version of their own, and a new one in a release if they have changed. Development builds shall have a version that no release has. | Implemented | `cargo xtask check-version`, `rust.yml`. [Release process](RELEASE_PROCESS.md) |

## 12. Hardware and enclosure (HW)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| HW-01 | The enclosure shall block light from the power supply LEDs. | Planned | TN: Enclosure |
| HW-02 | The enclosure shall not touch the drink pad in a way that affects weighing. | Planned | TN: Enclosure |
| HW-03 | The device shall run from a battery and show the battery level. | Deferred | TN: hardware supports it, firmware does not |
| HW-04 | The device shall reduce LED use when on battery. | Deferred | TN |
| HW-05 | The device shall log data and detailed errors to an SD card. | Deferred | TN: no hardware support |
| HW-06 | The device shall play tones, clicks and alarms through a speaker. | Deferred | TN: no hardware support |
