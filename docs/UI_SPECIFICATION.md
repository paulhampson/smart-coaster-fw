# Smart Coaster User Interface Specification

This document specifies the user interface of the Smart Coaster: the display, the encoder and button, the LED ring, the
update-mode screens and the host update tools. It was derived from the existing implementation.

- **Baseline:** commit `fcaa84b`, application 0.3.1, bootloader 0.4.0.
- **Related documents:** [REQUIREMENTS.md](REQUIREMENTS.md) gives the requirements and their status. IDs such as DSP-02 refer
  to it. [ARCHITECTURE.md](ARCHITECTURE.md) explains how the software works.
- **What it describes:** sections 1 to 9 describe what the current code does. Section 10 lists planned UI changes.
  Bugs are tracked in [GitHub issues](https://github.com/paulhampson/smart-coaster-fw/issues), not here.
- **Screenshots:** these were drawn on a computer by the firmware's own screen code, using example values. They show
  every pixel at three times its size, but they are not photographs of a coaster. The behaviour has not been checked
  on a device.

## Contents

1. [User interface hardware](#1-user-interface-hardware)
2. [Interaction rules](#2-interaction-rules)
3. [Screen map](#3-screen-map)
4. [Display conventions](#4-display-conventions)
5. [Monitoring screens](#5-monitoring-screens)
6. [Settings menu](#6-settings-menu)
7. [Other screens](#7-other-screens)
8. [LED ring](#8-led-ring)
9. [Firmware update interface](#9-firmware-update-interface)
10. [Planned changes](#10-planned-changes)

## 1. User interface hardware

| Part | Description | Use |
|---|---|---|
| Display | SH1106 OLED, 128 x 64 pixels, one colour | All text and graphics |
| Rotary encoder | Turns in steps, with no end stops | Move or change a value |
| Push button | Built into the encoder | Select |
| LED ring | 12 WS2812 colour LEDs | Progress at a glance, and state |
| Weighing platform | Load cell under the vessel | Detects placing, lifting and drinking |

There is no sound or touch input. Everything can be done with the encoder and button (SET-01).

## 2. Interaction rules

### 2.1 Inputs

| Input | Meaning |
|---|---|
| Turn clockwise | Next item, or increase the value being edited |
| Turn counter-clockwise | Previous item, or decrease the value being edited |
| Press | Select. Acts when the button goes down, not when it is released. |
| Release | Only used in test mode |
| Hold for 2 s, then release | Leaves test mode |
| Hold for 2 s at power-on | Starts update mode (section 9) |

- The encoder and button are debounced for 4 ms.
- Each whole encoder step counts as one. Part of a step and back does not count. Turning faster does not speed up
  changes. Above about 200 steps a second, steps are missed.
- Lists and fields wrap round: moving past the last item goes to the first, and the other way round.

### 2.2 Editing a value

The number, time, and date and time screens all work the same way.

```mermaid
stateDiagram-v2
    direction LR
    state "Moving between fields<br/>(field underlined)" as Move
    state "Editing a field<br/>(field inverted)" as Edit
    [*] --> Move
    Move --> Move: turn
    Move --> Edit: press on a field
    Edit --> Edit: turn changes the value
    Edit --> Move: press
    Move --> [*]: press on Save or Cancel
```

- `[Save]` stores the value and returns to the settings menu. `[Cancel]` returns without storing it.
- Save and Cancel are inverted when highlighted, because pressing them acts at once.
- There is no confirmation message after saving.

### 2.3 Display timeout

- The display goes blank after a period with no activity (DSP-10). The user can choose 5, 10, 15, 30 or 60 minutes.
  If any other number is stored, 30 minutes is shown and used.
- Button and encoder input, a change of screen, a step of calibration and a brightness change count as activity. On the
  monitoring screen, so do a vessel being placed or lifted, and the scale failing. New figures do not.
- While the display is on, other input in calibration and input on the full-screen errors (7.7) do not count as activity.
- Any activity turns the display back on. **The first press or encoder step only does that**, on every screen. It is not
  carried out, and nor is the release of that press. The next input is.
- The LEDs are not affected by the timeout.

## 3. Screen map

```mermaid
stateDiagram-v2
    [*] --> Starting
    Starting --> Monitoring: automatic
    Monitoring --> Settings: press
    Settings --> Monitoring: Exit
    state "Settings menu" as Settings {
        [*] --> Root
        Root --> DrinkMonitoring: select
        DrinkMonitoring --> Root: Back
        Root --> DeviceSystem: select
        DeviceSystem --> Root: Back
    }
    Settings --> Screen: select an action
    Screen --> Settings: done
    state "Target, Target time, Confirmation,<br/>Date and time, Calibration, Empty limit,<br/>Test mode, Heap status, Error log, About" as Screen
    Screen --> Error: scale failure in<br/>calibration or test mode
    Error --> [*]: restart needed
```

Returning from a screen opens the menu with the same item highlighted.

## 4. Display conventions

| Element | Style |
|---|---|
| Background | Black. All drawing is white. |
| Highlighted menu item | Whole row inverted |
| Field that can be edited | Underlined |
| Field being edited, and highlighted Save or Cancel | Inverted |
| Action or submenu | Right-pointing arrow at the right edge |
| Back or Exit | Left-pointing arrow at the right edge |
| Full-screen message | 6 x 10 font, centred, wrapped between words to 21 characters a line |

| Font (pixels) | Used for |
|---|---|
| 9 x 15 bold | Values on monitoring screen 1 |
| 8 x 13 bold | Values on monitoring screens 2 to 5 |
| 8 x 13 | Editable values, Save and Cancel |
| 7 x 13 bold | Menu headings |
| 6 x 13 bold | Titles of editing screens |
| 6 x 10 | Menu items, messages, status bar, diagnostics |
| 5 x 7 | Labels on monitoring screens 1 to 3 |

- **Language and units:** English, millilitres and grams. 1 g is treated as 1 ml.
- **Date and time:** `YYYY-MM-DD` and 24-hour `HH:MM` in the status bar. The editing screen uses `DD-MMM-YYYY`, for example
  `14-Mar-2026`.
- **Refresh:** the screen is redrawn after each input or data change and at least every 200 ms.

## 5. Monitoring screens

Monitoring is the normal state after start-up. The top 10 pixels are a status bar with the date on the left and the
time on the right (DSP-01).

A warning icon to the left of the time shows that the scale has failed (DSP-17). It stays until a vessel is next placed with
the scale working, also on the layouts in 5.2.

### 5.1 States

| Waiting for activity | Vessel placed | Vessel removed | Scale error |
|---|---|---|---|
| ![Waiting for activity](images/ui/mon-waiting.png) | ![Vessel placed](images/ui/mon-1.png) | ![Vessel removed](images/ui/mon-removed.png) | ![Scale error](images/ui/mon-error.png) |

| State | Shown when | Encoder | Button |
|---|---|---|---|
| Waiting for activity | From start-up until the first stable weight change of more than 10 g | No effect | Opens settings |
| Vessel placed | A stable increase of more than 10 g. After a scale error, also a decrease that leaves a vessel on the coaster | Changes layout | Opens settings |
| Vessel removed | A stable decrease of more than 10 g | Changes layout | Opens settings |
| Scale error | The scale cannot be read. A restart is needed. | No effect | Opens settings |

On layouts 1 to 4 the cup is shown only while a vessel is on the coaster. The line under it is always shown (DSP-09).

### 5.2 Layouts

Turning the encoder steps through five layouts and wraps round (DSP-02). The choice is saved and restored after a power
cycle (DSP-08). Layout 1 is the default.

| 1. Average and total | 2. Average against target | 3. Last hour against target |
|---|---|---|
| ![Layout 1](images/ui/mon-1.png) | ![Layout 2](images/ui/mon-2.png) | ![Layout 3](images/ui/mon-3.png) |

| 4. Amount to drink | 5. Amount to drink, with progress | Layout 2 in hourly mode |
|---|---|---|
| ![Layout 4](images/ui/mon-4.png) | ![Layout 5](images/ui/mon-5.png) | ![Layout 2 in hourly mode](images/ui/mon-2-hourly.png) |

| Label on screen | Value | Layouts |
|---|---|---|
| `average ml/hour` | Average rate for the day | 1, 2 |
| `current ml/hour` | Amount drunk in the last hour | 3 |
| `target ml/hour` | Daily mode: rate needed to reach the target in time. Hourly mode: the hourly target. | 2, 3 |
| `today ml`, `today's total ml` | Total since midnight. Returns to 0 within a minute after midnight. | 1, 2, 3 |
| `target total ml` | Daily target, or `--` in hourly mode | 2, 3 |
| `Drink N ml to stay on track` | Target rate minus the last hour's consumption, never below 0. In the final hour before the target time, and after it, this is all that is left of the daily target. | 4, 5 |
| Progress bar | Today's total as a share of the daily target, stopping at full | 5 |

Values are shown as whole numbers.

## 6. Settings menu

Pressing the button on a monitoring screen opens this menu (SET-02). A heading stays at the top, with up to five rows
below it.

| Settings | Drink Monitoring | Device & System | Device & System, scrolled |
|---|---|---|---|
| ![Settings](images/ui/menu-root.png) | ![Drink Monitoring](images/ui/menu-drink.png) | ![Device and System](images/ui/menu-device.png) | ![Device and System, scrolled](images/ui/menu-device-system.png) |

### 6.1 Contents

| Menu | Item | Type | Options or result | Shown if never set |
|---|---|---|---|---|
| **Settings** | Drink Monitoring | Submenu | | |
| | Device & System | Submenu | | |
| | About | Action | About screen (7.6) | |
| | Exit | Exit | Monitoring | |
| **Drink Monitoring** | Target type | Selector | Daily, Hourly | Daily |
| | Target | Action | Target screen for the current type (7.1) | 0 |
| | Daily Target Time | Action | Time screen (7.2) | 21:00 |
| | Clear logged data | Action | Confirmation screen (7.3) | |
| | Back | Back | Settings | |
| **Device & System** | *LEDs* | Section | | |
| | LED Brightness | Selector | Off, Low, Medium, High, Max | Medium |
| | *Display* | Section | | |
| | Brightness | Selector | Low, Medium, High | Medium |
| | Display timeout | Selector | 5, 10, 15, 30, 60 min | 30 min |
| | *System* | Section | | |
| | Set Date/Time | Action | Date and time screen (7.2) | |
| | Calibration | Action | Calibration (7.4) | |
| | Empty up to | Action | Empty limit screen (7.1) | 30 g |
| | Test Mode | Action | Test screen (7.5) | |
| | Heap Status | Action | Heap screen (7.5) | |
| | Error Log | Action | Error log screen (7.8) | |
| | Clear Error Log | Action | Confirmation screen (7.3) | |
| | Update Mode | Action | Confirmation screen (7.3). Not shown with a bootloader from release v2026.1.0 or earlier | |
| | Back | Back | Settings | |

### 6.2 Behaviour

- **Selectors:** each press moves to the next option and wraps round. The change applies and is saved at once. There is
  no undo.
- **Sections** are centred headings. They cannot be selected and the highlight skips them.
- **Scrolling:** the highlighted item is the second row, with the one before it above. The first item is an exception
  when it is at the top. Near the end of a menu, the rows stay full and the highlight moves down instead.
- **Opening** the menu from a monitoring screen highlights the first item of Settings (SET-05). After another screen,
  such as Target, the item that opened it is still highlighted.
- **Back** opens the Settings menu with the submenu that was open highlighted.
- The menu stays open until the user chooses Exit.

## 7. Other screens

### 7.1 Target and empty limit

| Moving between digits | Editing a digit | Save highlighted | Hourly target | Empty limit |
|---|---|---|---|---|
| ![Digit underlined](images/ui/num-hover.png) | ![Digit inverted](images/ui/num-active.png) | ![Save highlighted](images/ui/num-save.png) | ![Hourly target](images/ui/num-hourly.png) | ![Empty limit](images/ui/num-empty-limit.png) |

| Setting | Title | Range | Digits |
|---|---|---|---|
| Daily target | `Daily Target` | 0 to 10000 ml/day | 5 |
| Hourly target | `Hourly Target` | 0 to 1000 ml/hour | 4 |
| Empty limit | `Empty up to` | 10 to 999 g | 3 |

- The leftmost digit is selected first, then the order is left to right, Save, Cancel.
- Each step adds or subtracts the place value of the digit, so it carries into the others. For example, adding 100 to
  1950 gives 2050.
- The value stops at the ends of the range. Subtracting more than is left gives the lowest value.
- **The empty limit** matters only after a scale error (SET-15). The last weight up to this limit when a vessel was lifted
  counts as the empty coaster. More than that is a vessel that something was taken out of. The coaster uses this to tell a
  drink during the error from a lifted vessel.

### 7.2 Time, and date and time

| Daily target time | Date and time | Editing the month |
|---|---|---|
| ![Daily target time](images/ui/time.png) | ![Date and time](images/ui/datetime.png) | ![Editing the month](images/ui/datetime-active.png) |

| Screen | Field order | On Save |
|---|---|---|
| `Daily Target Time` | Hour, minute, Save, Cancel | Stores the time |
| `System Date & Time` | Day, month, year, hour, minute, Save, Cancel | Sets the clock within about 1 s |

- Minutes carry into hours. On the date and time screen, hours carry into days, and days into months. On the target
  time screen, the time wraps at midnight.
- Changing the month or year keeps the day, or uses the last day of the month if that day does not exist.
- The date and time screen starts from the current time and does not advance while it is open.

### 7.3 Confirmation

![Confirmation](images/ui/confirm.png)

Shown before clearing the logged data, and before clearing the error log. `[No]` is highlighted first (SET-10). Turning
either way swaps between `[Yes]` and `[No]`. Both return to the settings menu. For the logged data, `[Yes]` also clears
the log and sets the day's total and last-hour figure to 0. For the error log, `[Yes]` only clears that log.

![Confirmation for the error log](images/ui/confirm-error-log.png)

Also shown before starting update mode (BOOT-09). `[Yes]` then restarts the coaster, and the bootloader shows
`Waiting for new firmware transfer` (9.1). A setting changed just before is kept. If the request cannot be stored, the coaster
stays in the menu and adds `Setting not saved` to the error log.

![Confirmation for update mode](images/ui/confirm-update-mode.png)

### 7.4 Calibration

| 1 | 2 | 3 | 4 |
|---|---|---|---|
| ![Remove items](images/ui/cal-1.png) | ![Please wait](images/ui/cal-2.png) | ![Put 500 g on](images/ui/cal-3.png) | ![Complete](images/ui/cal-4.png) |

| Step | User action | Next |
|---|---|---|
| 1. Empty the coaster | Press | 2, while it measures the empty weight |
| 2. Please wait | None | 3, or 4 the second time |
| 3. Add a 500 g mass | Press | 2, while it measures the mass |
| 4. Complete | None | Settings menu after 2 s |

The encoder has no effect, and there is no way to cancel. A press during step 2 is ignored. If the scale fails, or the
500 g mass is not detected, the error screen (7.7) appears and the old calibration is kept.

### 7.5 Diagnostics

| Test mode | Heap status |
|---|---|
| ![Test mode](images/ui/test.png) | ![Heap status](images/ui/heap.png) |

- **Test mode** counts encoder steps each way and button presses, and shows the live weight, date and time. Counts are
  kept until restart. Hold the button for at least 2 s and release it to leave (SYS-02). The screen does not say this.
- **Heap status** shows memory use when the screen was opened. Press to leave.

### 7.6 About

![About](images/ui/about.png)

Shows these lines (SET-12):

| Line | Shows |
|---|---|
| `Pkg` | The version of the release that the application came from |
| `App` | The application's own version |
| `Boot` | The version of the bootloader on the coaster. `unknown` for one from release v2026.1.0 or earlier |
| `Commit` | The commit. A `+` after it means the firmware was built with uncommitted changes |
| `Tag` | The release tag, if the commit has the one for its package version, or `No tag`. Empty if the build had no git details |
| `License`, `Repository` | The licence and repository address |

A version that ends in `.999-dev` is a development build, made after the release that the first two numbers name. One that
ends in `-alpha`, `-beta` or `-rc` and a number came before the full release.

Lines that are too long scroll left by one character at each redraw, then start again. Turning the encoder moves the list
up or down by one line, and it stops at each end. An arrow at the right edge points down beside the last row if there are
lines below, and up beside the first row if there are lines above. Press to leave.

### 7.7 Start-up and errors

| Starting | Error |
|---|---|
| ![Starting](images/ui/startup.png) | ![Error](images/ui/error.png) |

| Message | Cause |
|---|---|
| `Scale calibration failed` | The scale failed during calibration, or the 500 g mass was not detected |
| `Scale reading failed` | The scale failed in test mode |

On both error screens, input only turns the display back on (2.3). The coaster must be restarted.

### 7.8 Error log

| An error that has ended | One that has not | Power lost during it |
|---|---|---|
| ![Ended](images/ui/error-log-ended.png) | ![Not ended](images/ui/error-log-now.png) | ![Power lost](images/ui/error-log-power-lost.png) |

| One with no length | No errors |
|---|---|
| ![One moment](images/ui/error-log-moment.png) | ![No errors](images/ui/error-log-none.png) |

Shows one error at a time, the newest first. The log keeps the newest 100 (NVM-08).

| Shown as | Logged when | Ends when |
|---|---|---|
| `Scale not answering` | A regular reading fails | A regular reading works |
| `Calibration failed` | The scale fails during calibration, or the mass is not detected | At once |
| `Clock not answering` | The clock cannot be read | It can be read |
| `Clock was not set` | A new date and time cannot be stored in the clock | At once |
| `Display not answering` | A picture cannot be sent to the display | One can be sent |
| `Setting not saved` | A setting cannot be written to flash | At once |
| `Drink log not written` | An entry of the consumption log is lost | At once |
| `Drink log not read` | The consumption log cannot be read | At once |
| `Unknown error` | Newer firmware logged an error that this firmware does not know | |

- Turn clockwise for an older error, and back for a newer one. It stops at each end. A new error does not change which
  one is shown.
- Press to leave.
- The same error again within an hour adds to its entry, which has the first and last time and counts how often it
  happened.
- An error with no length shows `At` in place of `From` and `To`, if it happened once.
- A time that is not known is shown as `not known`.

## 8. LED ring

| When | Colour (RGB) | Pattern |
|---|---|---|
| Starting | Off | |
| Monitoring, no more than 50 ml/hour behind target | Green (50, 168, 82) | Rotating, repeats every 4 s |
| Monitoring, more than 50 and up to 200 behind | Amber (245, 203, 66) | Rotating, repeats every 4 s |
| Monitoring, more than 200 behind | Red (227, 54, 54) | Rotating, repeats every 1.3 s |
| Settings menu | Purple (191, 64, 191) | Steady |
| Calibration: empty the coaster | Red (255, 0, 0) | Steady |
| Calibration: add the mass | Violet (177, 3, 252) | Pulsing, 2.5 times/s |
| Calibration: complete | Green (0, 255, 0) | Rotating, repeats every 1 s |
| About | Rainbow | Rotating, 0.5 turns/s |
| Test mode | Red, then green, then blue | One LED at a time round the ring, 10 s for all three |
| Error screen, and scale error while monitoring | Red (255, 0, 0) | Pulsing, 2.5 times/s |

- **"Behind target"** is the target rate minus the amount drunk in the last hour. In daily mode, in the final hour before
  the target time and after it, the amount still to drink is used instead.
- **Rotating** patterns have waves of light round the ring: three while monitoring, and two for calibration. Half of each
  wave is at full brightness, and the other half fades to dark and back.
- **Smooth fades:** the LEDs are updated 240 times a second. At low brightness, an LED switches quickly between two
  neighbouring steps, to show light between them.
- **When the monitoring screen opens,** the LEDs show progress at once, from the latest figures. After a start they stay
  off until there are some.
- **A scale error while monitoring** pulses for as long as the message is on the monitoring screen (5.1). In the settings
  and on other screens, the LEDs keep the pattern of that screen.
- **Other screens** keep the pattern from the screen before. The number, time, date, confirmation and heap screens
  therefore stay purple.
- **Brightness** follows the LED Brightness setting on every screen. Off turns all patterns off.

| Setting | Off | Low | Medium | High | Max |
|---|---|---|---|---|---|
| LED level (0-255) | 0 | 75 | 128 | 200 | 255 |
| Display contrast (0-255) | - | 0 | 128 | 255 | - |

## 9. Firmware update interface

### 9.1 On the coaster

There are two ways to start update mode:

- **From the menu:** choose `Device & System` > `Update Mode`, then `[Yes]` (BOOT-09). Coasters with a bootloader from release
  v2026.1.0 or earlier do not have this option.
- **With the button:** hold it while powering on, and keep holding it until `Waiting for new firmware transfer` is shown.
  That takes 2 s (BOOT-01). Coasters with the bootloader of release v2026.1.0 need about 4.6 s.

| Step | Screen | Shown |
|---|---|---|
| 1 | ![Bootloader starting](images/ui/boot-1.png) | Briefly at every power-on |
| 2 | ![Hold button](images/ui/boot-2.png) | While the button is held. Releasing it early starts the coaster normally. |
| 3 | ![Waiting for firmware](images/ui/boot-3.png) | After 2 s, until a transfer starts |
| 4 | ![Transferring](images/ui/boot-4.png) | During the transfer, with the number of chunks received |
| 5 | ![Installing](images/ui/boot-5.png) | When the firmware has been received and checked |

- A normal start shows `Starting up...`, the same message as the application, so the change-over is not visible.
- If the firmware fails its check, no message is shown and the existing firmware starts.
- If the firmware is too large, or an update is started again part-way, step 3 is shown again.
- There is no way to cancel update mode except to remove power.
- The display is at full brightness, and the bootloader does not drive the LEDs.

### 9.2 Web page

The page needs a browser with Web Serial, such as Chrome, Edge or Opera.

| Control | Action |
|---|---|
| **Load Latest Release** | Loads the latest release. The version is shown beside the button. |
| **Select Local Firmware File** | Loads a `.bin` file. The size is shown. |
| **Connect and Upload to Device** | Asks the user to choose a serial port, then starts the upload at once |
| **Disconnect** | Closes the connection. Available only while connected. |
| **Show debug messages** | Shows or hides debug messages in the log, including earlier ones. Off when the page opens. |

| Status | Meaning |
|---|---|
| `Ready` | Waiting for the user |
| `Downloading latest release...` | Fetching the release |
| `Download Failed` | The release could not be fetched |
| `Connected`, `Initializing...`, `Uploading...` | Upload stages. A progress bar and chunk count are shown. |
| `Complete` | The session ended. Changes to `Disconnected` after about 0.5 s. |
| `Upload Failed` | The upload stopped, and the connection is closed. The user can connect again. |
| `Connection Failed` | The port could not be opened, no port was chosen, or the browser has no Web Serial |
| `Disconnected` | The connection is closed |

The log shows successes in green, information in blue and errors in red, each with a time. After an upload, it tells the
user to wait while the coaster installs the firmware and starts. Choosing Connect with no firmware loaded only adds an
error to the log.

A failed upload adds one error to the log, "Upload failed:" with the reason. Then the log says "To try again, restart the
coaster in update mode, then connect again". The firmware file stays loaded. If the user chooses Disconnect during an
upload, the log shows no error.

Debug messages are grey, and hidden unless **Show debug messages** is ticked. There are several for each chunk.

The chunk count is the number of chunks sent, out of the total. It starts at 1 and reaches the total with the last chunk.
If the firmware file is empty, the upload fails with "The firmware file is empty." and nothing is sent to the coaster.
If it is over 2 MB, the upload fails with "The firmware file is too large. The coaster has room for 2 MB.", also before
anything is sent.

If the coaster sends nothing for 10 s, or for 120 s after the last chunk, the upload fails with "The coaster did not
answer. Turn it off, then turn it on again with the button held, and try again."

If the coaster has a newer bootloader and sends something that the page does not know, the upload fails with "The coaster
has a newer bootloader than this page knows. Reload the page, and try again."

### 9.3 Command-line tool

```text
firmware-loader-cli [--port <port>] [--log-level <level>] <firmware.bin>
```

| Option | Default | Values |
|---|---|---|
| `--port` | The first port found | Any serial port. The tool lists those available. |
| `--log-level` | `info` | `trace`, `debug`, `info`, `warn`, `error` |

It shows a progress bar with the time left and the chunk count, which works as on the web page. If the update fails after
the last chunk, the full bar stays on the screen.

When the coaster has accepted the image, the bar is removed and the tool says "Firmware transfer completed - please wait
for device to load firmware and boot", with exit code 0.

If the firmware file is left out, it stops before it opens a port, with the message "No firmware file path provided" and
exit code 1.

If the file is empty, it stops before it sends anything, with the message "The firmware file is empty." and exit code 1.

If the file is over 2 MB, or the coaster does not answer, it stops with the same message as the web page, and exit code 1.
The time limits are also the same.

If the coaster has a newer bootloader and sends something that the tool does not know, it stops with the message "The
coaster has a newer bootloader than this tool knows. Download the latest version of the tool, and try again." and exit
code 1.

## 10. Planned changes

These requirements would change this specification. [REQUIREMENTS.md](REQUIREMENTS.md) has the full text, and the
[roadmap](ROADMAP.md) says when each is planned.

| Area | Requirements |
|---|---|
| Monitoring screens | DSP-11 to DSP-16: celebration, flight path, hourly bars, cup icon in the status bar, daily bars, custom screens. TGT-09: streaks |
| Corrections | MON-10 to MON-12: change today's total, and a question about a large drink |
| Controls | SET-16: hold the button for the settings. A short press then opens the corrections |
| Settings | MON-14 absence time, TGT-07 maximum target, TGT-08 start of the day, TGT-10 target for today, SET-11 long press to clear data, SET-13 menu timeout, SET-14 factory reset, NVM-09 storage status |
| Scale | WGH-06 recover from a scale error, WGH-08 cancel calibration, WGH-09 to WGH-11 scale mode with units and a timer |
| LEDs | LED-04, LED-05 and LED-07 to LED-13: reminders, missing vessel, switches, thresholds, colours, patterns without motion, smooth changes, order of priority |
| Time | TIM-03 to TIM-05: time zone, daylight saving, display format. TIM-06 alarm, TIM-07 Pomodoro, TIM-08 quiet time |
| Web page | HOST-09 settings and clock, HOST-10 live data and history |
