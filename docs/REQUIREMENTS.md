# Smart Coaster Requirements

Baseline: `smart-coaster-fw` at `fcaa84b`, application 0.3.1, bootloader 0.4.0.

Requirements come from what the code does today, the ideas in [TASK NOTES.md](TASK%20NOTES.md) (TN), and additions agreed when this document was reviewed (Review).

| Status | Meaning |
|---|---|
| Implemented | Present in the code. Judged by reading the source, not by testing on a device. |
| Partial | Some of it works, or a defect stops it being fully met. The note says what is missing. |
| Planned | Agreed or in the task notes, not yet built. |
| Proposed | A possible feature, not yet decided. Includes task notes marked `?`. |
| Deferred | Listed in the task notes as de-prioritised. |

IDs are permanent: do not renumber or reuse them. `APP` is `smartcoaster-application/src`, `BL` is `smartcoaster-bootloader/src`.

## 1. Weighing and calibration (WGH)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| WGH-01 | The device shall measure the weight on the coaster in grams at least 4 times per second. | Implemented | `APP/application/weighing_manager.rs` |
| WGH-02 | The user shall be able to calibrate the scale through on-screen steps: empty the coaster, then place a 500 g mass. | Implemented | `APP/application/application_manager.rs` |
| WGH-03 | Calibration shall measure the sensor noise and discard that many low-order bits from later readings. | Implemented | `APP/weight/weight.rs` |
| WGH-04 | Calibration values shall survive a power cycle. | Implemented | `APP/weight/weight.rs` |
| WGH-05 | The device shall show an error message if a scale reading or calibration fails. | Implemented | `application_manager.rs`, `drink_monitoring.rs` |
| WGH-06 | The device shall recover from a scale error without a restart. | Planned | `TODO - error recovery?` in `drink_monitoring.rs`. Today the user must restart the device. |
| WGH-07 | Calibration shall not change the consumption total. | Planned | Review. Today, swapping a heavier vessel for the 500 g mass can be counted as a drink. |
| WGH-08 | The user shall be able to cancel calibration. | Planned | Review. Once started, it can only be completed or powered off. |

## 2. Drink monitoring (MON)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| MON-01 | After power-up the device shall wait for a weight change of more than 10 g before showing monitoring data. | Implemented | `APP/drink_monitor/drink_monitoring.rs` |
| MON-02 | The device shall treat a stable weight change of more than 10 g as a vessel being placed or removed. A weight is stable when 4 consecutive readings are within 5 g. | Implemented | `drink_monitoring.rs` |
| MON-03 | When a vessel is placed, the device shall count the weight lost since the last placement as consumption, at 1 g = 1 ml. | Implemented | `drink_monitoring.rs` |
| MON-04 | A weight gain between placements shall be treated as a refill and not change consumption. | Implemented | `drink_monitoring.rs` |
| MON-05 | The device shall keep a total for the current day and reset it at midnight. | Partial | The total resets, but the display keeps showing the old one until the next drink. See finding F7. |
| MON-06 | The device shall calculate the day's average rate (ml/hour since midnight), using at least 1 hour as the divisor. | Implemented | `drink_monitoring.rs` |
| MON-07 | The device shall calculate consumption over the last hour, updating it on each drink and recalculating it every 60 s. | Implemented | TN still lists this as open, but the code does it. |
| MON-08 | Today's total and the last-hour figure shall be restored after a power cycle. | Partial | The log holds roughly 10-11 hours (see NVM-04), so drinks earlier in the day than that are lost from the total. |
| MON-09 | Monitoring shall continue while the user is in the settings menu. | Partial | Monitoring stalls after about 2-3 minutes outside the monitoring screen. See finding F1. |
| MON-10 | The user shall be able to add or subtract consumption manually. | Planned | TN: Monitoring functionality |
| MON-11 | When a drink exceeds a large-consumption threshold, the device shall ask whether the vessel was changed. | Planned | TN: Application logic. Whether to use a fixed threshold or learned history is undecided. |
| MON-12 | The large-consumption threshold shall be settable. | Planned | TN: Settings menu |
| MON-13 | After the vessel has been absent for a set time, the device shall return to "waiting for activity" and assume a new vessel next time. | Planned | TN: Application logic |
| MON-14 | The absence time in MON-13 shall be settable. | Proposed | TN: "Settable timeout?" |
| MON-15 | The user shall be able to reset current consumption so that they are back on target. | Proposed | TN: Settings menu |

## 3. Targets (TGT)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| TGT-01 | The user shall be able to choose a daily or an hourly target. | Implemented | `APP/hmi/screens/settings_menu` |
| TGT-02 | The daily target shall be settable from 0 to 10,000 ml, and the hourly target from 0 to 1,000 ml. | Implemented | `APP/storage/settings/mod.rs` |
| TGT-03 | The user shall be able to set the time by which the daily target should be reached. | Implemented | `settings_screens/set_time.rs` |
| TGT-04 | In daily mode, the required hourly rate shall be the remaining target divided by the hours left, with a minimum of 1 hour. | Implemented | `drink_monitoring.rs` |
| TGT-05 | Changing the target type, value or time shall take effect without a restart. | Implemented | `drink_monitoring.rs` |
| TGT-06 | In hourly mode, the target shall apply to consumption over the last hour only, not to an average across the day. | Implemented | `drink_monitoring.rs`, `led_manager.rs`. Meaning confirmed in review. |
| TGT-07 | The user shall be able to set whether the target is a minimum or a maximum. | Planned | TN: Settings menu |
| TGT-08 | The user shall be able to set the start and end of the day. | Proposed | TN: "Day start? / end" |
| TGT-09 | Hourly mode shall track streaks of meeting the target. | Proposed | Review: possible future feature |

## 4. Display (DSP)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| DSP-01 | The monitoring screen shall show the date and time in a top status bar. | Implemented | `monitoring/top_status_bar.rs` |
| DSP-02 | The user shall be able to switch between monitoring screens by turning the encoder. | Partial | Works, but turning quickly can crash the device. See finding F5. |
| DSP-03 | One screen shall show the day's average rate and total. | Implemented | `monitoring_screen_1.rs` |
| DSP-04 | One screen shall show the day's average rate and total against their targets. | Implemented | `monitoring_screen_2.rs` |
| DSP-05 | One screen shall show the last-hour rate and day's total against their targets. | Implemented | `monitoring_screen_3.rs` |
| DSP-06 | One screen shall show how much to drink to stay on track. | Implemented | `monitoring_screen_4.rs` |
| DSP-07 | One screen shall show how much to drink to stay on track, with a progress bar towards the daily target. | Implemented | `monitoring_screen_5.rs`. The bar has no defined meaning in hourly mode. |
| DSP-08 | The selected monitoring screen shall be restored after a power cycle. | Implemented | `monitoring/mod.rs` |
| DSP-09 | Screens 1-4 shall show whether a vessel is on the coaster. | Implemented | `monitoring_screen_1.rs` to `_4.rs` |
| DSP-10 | The display shall turn off after a settable period of inactivity and turn on again on user input. | Partial | It does not stay off while monitoring, and new timeout values are applied wrongly. See findings F2 and F3. |
| DSP-11 | The device shall show a celebration screen when the daily target is reached. | Planned | TN: Monitoring functionality |
| DSP-12 | A screen shall show progress against the target "flight path". | Planned | TN: Display ideas |
| DSP-13 | A screen shall show consumption rate over the last N hours as a bar graph. | Planned | TN: Display ideas |
| DSP-14 | The top status bar shall include a cup status icon. | Planned | TN: Display ideas |
| DSP-15 | The device shall show the consumption history as a graph. | Planned | TN: Historical log |
| DSP-16 | The user shall be able to build custom screens from standard widgets. | Proposed | TN: Monitoring functionality |

## 5. Settings and controls (SET)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| SET-01 | All functions shall be usable with one rotary encoder and its push button, with both debounced. | Implemented | `APP/hmi/inputs.rs` |
| SET-02 | Pressing the button on the monitoring screen shall open the settings menu. | Implemented | `monitoring/mod.rs` |
| SET-03 | The settings menu shall group options under Drink Monitoring, Device & System, and About. | Implemented | `settings_menu/mod.rs` |
| SET-04 | Every turn of the encoder in a menu shall move the highlight to the next selectable item. | Partial | In Device & System, two clicks are needed before scrolling starts (TN), and scrolling up can stop on a section heading. See finding F6. |
| SET-05 | Opening the settings menu shall start at the first item. | Partial | TN: it returns to "Exit". |
| SET-06 | The user shall be able to set display brightness to low, medium or high. | Implemented | `settings_menu/display_options.rs` |
| SET-07 | The user shall be able to set the display timeout to 5, 10, 15, 30 or 60 minutes. | Partial | The value is saved, but it is wrong until restart (F3). When unset, the menu shows 30 min but 15 min is used. |
| SET-08 | The user shall be able to set LED brightness to off, low, medium, high or max. | Implemented | `settings_menu/led_brightness_options.rs` |
| SET-09 | Number, time and date screens shall let the user edit each field or digit, then save or cancel. | Implemented | `settings_screens/set_*.rs` |
| SET-10 | The user shall be able to clear the consumption history after confirming; the default choice shall be "No". | Implemented | `settings_screens/confirmation.rs` |
| SET-11 | Clearing the history shall need a long press, with a bar that fills to show progress. | Planned | TN: Settings menu. Would replace the Yes/No screen in SET-10. |
| SET-12 | The About screen shall show the version, commit, release tag, licence and repository address. | Implemented | `settings_screens/about.rs` |
| SET-13 | The device shall leave the settings menu after a period of inactivity. | Planned | TN: Settings menu |
| SET-14 | The user shall be able to restore factory settings. | Planned | TN: Sys config, NVM |

## 6. LEDs (LED)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| LED-01 | While monitoring, the LED ring shall show how the last-hour rate compares with the target rate: green down to 50 ml/hour below, amber from 50 to 200 below, and red, moving faster, beyond 200 below. | Implemented | `APP/application/led_manager.rs`. In the final hour before the target time, the remaining amount is used instead. |
| LED-02 | The LEDs shall have distinct patterns for settings, calibration steps, test mode, About and errors. | Implemented | `led_manager.rs` |
| LED-03 | LED animations shall update 30 times per second. | Implemented | `led_manager.rs` |
| LED-04 | The LEDs shall flash as a reminder when a set time has passed since the last drink. | Planned | TN: Feature list |
| LED-05 | The LEDs shall become more vigorous the longer the vessel is missing. | Planned | TN: Behaviours when vessel is missing |
| LED-06 | The user shall be able to set an LED inactivity timeout. | Planned | TN: Settings menu |
| LED-07 | The user shall be able to turn the missing-vessel indication on or off. | Planned | TN: Settings menu |
| LED-08 | The user shall be able to turn the outside-target indication on or off. | Planned | TN: Settings menu |
| LED-09 | The user shall be able to choose LED patterns without motion. | Planned | TN: Settings menu |
| LED-10 | The user shall be able to set the thresholds in LED-01. | Planned | TN: Settings menu |
| LED-11 | The user shall be able to choose the colours in LED-01. | Proposed | TN: "colour selection?" |
| LED-12 | The LEDs shall change smoothly between states. | Planned | TN: low priority |

## 7. Time (TIM)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| TIM-01 | The device shall keep the date and time in a DS3231 real-time clock. | Implemented | `APP/rtc` |
| TIM-02 | The user shall be able to set the date and time. | Implemented | `settings_screens/set_date_time.rs` |
| TIM-03 | The user shall be able to set a time zone. | Planned | TN: Timezones, Sys config |
| TIM-04 | The device shall adjust for daylight saving time. | Planned | TN: Timezones |
| TIM-05 | The user shall be able to choose the time display format. | Planned | TN: Timezones |
| TIM-06 | The device shall offer a visual alarm. | Proposed | TN: Feature list |
| TIM-07 | The device shall offer a Pomodoro mode. | Proposed | TN: Feature list |

## 8. Storage and data (NVM)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| NVM-01 | User settings shall survive a power cycle. | Implemented | `APP/storage/settings` |
| NVM-02 | Settings and history shall survive a firmware update. | Implemented | `memory_common.x`: kept in flash outside the firmware partitions |
| NVM-03 | The device shall log consumption, targets and totals with a timestamp at least every 60 s and on every drink. | Implemented | `drink_monitoring.rs` |
| NVM-04 | When the log is full, the oldest entries shall be overwritten. | Implemented | `historical/log_config.rs`. Capacity is 32 KB, estimated at 10-11 hours at one entry a minute. |
| NVM-05 | Reading the log shall not interrupt the LEDs or user input. | Implemented | `main.rs`: higher-priority tasks |
| NVM-06 | Log read requests shall be handled when they arrive rather than by polling. | Planned | TN: Bugs. Polled every 200 ms today. |
| NVM-07 | The history log shall have its own partition object. | Planned | TN: Historical log |
| NVM-08 | The device shall keep an error log. | Planned | TN: NVM. A placeholder in `log_config.rs` panics if used. |
| NVM-09 | The device shall show storage status in the system settings. | Planned | TN: Sys config |
| NVM-10 | The user shall be able to transfer the consumption history over USB. | Planned | TN: Historical log. Confirmed as planned in review. |
| NVM-11 | The device shall stream live consumption data over USB to a local web page. | Planned | TN: Feature list. Confirmed as planned in review. |

## 9. Bootloader and firmware update (BOOT)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| BOOT-01 | Holding the encoder button for 2 s at power-on shall start update mode; releasing it early shall start the application. | Implemented | `BL/main.rs` |
| BOOT-02 | The display shall show update progress: hold prompt, waiting, chunks transferred, installing. | Implemented | `BL/display.rs` |
| BOOT-03 | In update mode the device shall appear as a USB serial device and accept firmware over it. | Implemented | `BL/usb/firmware_downloader.rs` |
| BOOT-04 | Each 256-byte chunk shall be checked with a CRC32 and requested again if it is wrong. | Implemented | `firmware_downloader.rs` |
| BOOT-05 | The whole image shall be checked with Ascon-Hash256 before it is installed; on a mismatch the existing firmware shall be kept. | Implemented | `firmware_downloader.rs` |
| BOOT-06 | If new firmware does not confirm that it started, the next boot shall restore the previous version. | Implemented | `embassy-boot`; `main.rs` calls `mark_booted` |
| BOOT-07 | The bootloader and host shall exchange their real version numbers. | Partial | The fields exist but are always 0.0.0. |
| BOOT-08 | Each device shall report a unique USB serial number. | Planned | `TODO` in `firmware_downloader.rs`; fixed at `12345678`. |
| BOOT-09 | The user shall be able to start update mode from the settings menu. | Proposed | TN: Feature list |
| BOOT-10 | The bootloader shall reject an image that is too large before the transfer starts. | Planned | Review. Today the write fails part-way and the device resets. |

## 10. Host update tools (HOST)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| HOST-01 | A command-line tool for Linux, Windows and macOS shall send a firmware file to the device and show progress. | Partial | Works when a file is given. If the file path is left out, the tool uses its own program file as the firmware. |
| HOST-02 | The command-line tool shall let the user choose the serial port and log level. | Implemented | `firmware-loader-cli/src` |
| HOST-03 | A web page shall update the device through Web Serial, using the latest release or a local file. | Implemented | `web-interface/index.html` |
| HOST-04 | The host tools shall report whether the device accepted the firmware. | Partial | A rejected image is treated as a success. See finding F4. |
| HOST-05 | The web page shall show its own version and the latest firmware version. | Implemented | `index.html`, `rust.yml` |

## 11. System, diagnostics and build (SYS)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| SYS-01 | The firmware shall run on PCB revision 1: RP2040, 16 MB flash, SH1106 display, 12 WS2812 LEDs, HX711 and DS3231. | Implemented | `APP/main.rs` |
| SYS-02 | Test mode shall show encoder, button, weight and clock readings and cycle the LEDs; holding the button for 2 s shall exit. | Implemented | `settings_screens/test_mode.rs` |
| SYS-03 | The device shall show heap usage in the system settings. | Implemented | `settings_screens/heap_status.rs` |
| SYS-04 | LED, input, weighing and clock tasks shall run at higher priority than display, storage and monitoring tasks. | Implemented | `main.rs`. Single core; multicore is blocked by embassy issue 1634. |
| SYS-05 | CI shall build the bootloader, application, command-line tool and web page for every push to `main` and every pull request. | Implemented | `.github/workflows/rust.yml` |
| SYS-06 | A `v*` tag shall create a draft release, and a `web-interface-v*` tag shall publish the web page. | Implemented | `rust.yml` |
| SYS-07 | The menu library shall provide a builder that handles menus starting with a section heading. | Planned | `simple-embedded-graphics-menu/TODO.md`. A workaround is in place. |
| SYS-08 | Consumption calculations shall have automated tests, run in CI. | Planned | Review. The only two tests in the repository are placeholders. |

## 12. Hardware and enclosure (HW)

| ID | Requirement | Status | Source / note |
|---|---|---|---|
| HW-01 | The enclosure shall block light from the power supply LEDs. | Planned | TN: Enclosure |
| HW-02 | The enclosure shall not touch the drink pad in a way that affects weighing. | Planned | TN: Enclosure |
| HW-03 | The device shall run from a battery and show the battery level. | Deferred | TN: hardware supports it, firmware does not |
| HW-04 | The device shall reduce LED use when on battery. | Deferred | TN |
| HW-05 | The device shall log data and detailed errors to an SD card. | Deferred | TN: no hardware support |
| HW-06 | The device shall play tones, clicks and alarms through a speaker. | Deferred | TN: no hardware support |

## Findings behind the Partial statuses

These come from reading the code. None has been reproduced on a device. For F1, a small test program confirmed that the message queue blocks at the 11th unread message; for F3, one confirmed the overflow values.

| ID | Finding | Affects |
|---|---|---|
| F1 | **Settings can freeze the device.** Outside the monitoring screen, nothing reads the application's copy of the drink-monitor messages. That queue holds 10, so the monitor blocks after about 2-3 minutes. It then stops reading application messages, and once that 20-message queue fills, button and encoder input is discarded. Only a power cycle recovers it. | MON-09 |
| F2 | **The display does not stay off while monitoring.** The 60 s monitoring update counts as activity, so timeouts of 5 minutes or more never expire. | DSP-10 |
| F3 | **A new display timeout is wrong until restart.** `new_display_timeout * 60` overflows a `u8`: 5, 10, 15, 30 and 60 min become 44, 88, 132, 8 and 16 s in a release build. | DSP-10, SET-07 |
| F4 | **A rejected update looks successful.** The host code ignores the reason in the device's goodbye message. The web page shows "Complete" and the command-line tool exits without an error. | HOST-04 |
| F5 | **Fast screen switching can crash the device.** Each step queues a setting save. The queue holds 4, and a full queue causes a panic. This is most likely during the log read each minute. | DSP-02 |
| F6 | **Scrolling up in a submenu can land on a heading.** `navigate_up` in the menu library checks the root menu instead of the open submenu. | SET-04 |
| F7 | **The day's total stays on screen after midnight.** The reset does not send the new total to the display, so yesterday's figure shows until the next drink. | MON-05 |

`docs/MESSAGE_SPECS.md` also says messages use msgpack, but the code uses CBOR.
