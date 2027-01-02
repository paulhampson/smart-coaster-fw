# Decision records

One record for each change, approved by the developer before the change is made. [AGENTS.md](../../AGENTS.md) has the
rules, and [TEMPLATE.md](TEMPLATE.md) is the starting point for a new record.

## Index

Newest last. IDs always increase and are never reused.

| ID | Title | Status |
|---|---|---|
| [DR-0001](DR-0001-on-target-tests-in-rust.md) | Write the on-target tests in Rust | Approved |
| [DR-0002](DR-0002-manual-on-target-report-gates-releases.md) | Gate firmware releases on a manually produced on-target report | Approved |
| [DR-0003](DR-0003-agents-md-as-single-rule-source.md) | Keep agent rules in AGENTS.md, and point CLAUDE.md to it | Approved |
| [DR-0004](DR-0004-test-commands-over-usb-serial.md) | Carry the test commands over USB serial instead of UART | Approved |
| [DR-0005](DR-0005-static-checks-in-ci.md) | Run the static checks in CI | Approved |
| [DR-0006](DR-0006-smartcoaster-core-crate.md) | Move hardware-independent application code to smartcoaster-core | Approved |
| [DR-0007](DR-0007-unit-tests-in-ci.md) | Run unit tests in CI and mark known bugs as expected failures | Approved |
| [DR-0008](DR-0008-hardware-traits.md) | Replace hardware types with traits in the application logic | Approved |
| [DR-0009](DR-0009-drink-calculations.md) | Split drink calculations from message handling, and complete the unit tests | Approved |
| [DR-0010](DR-0010-display-recorder-and-golden-images.md) | Record what the display is sent, and compare every screen with a reference image | Approved |
| [DR-0011](DR-0011-testable-download-loop.md) | Move the download loop to its own crate and test whole firmware transfers | Approved |
| [DR-0012](DR-0012-drink-monitor-and-application-component-tests.md) | Test the drink monitor and the application manager as whole tasks | Approved |
| [DR-0013](DR-0013-host-tool-tests.md) | Test the command-line tool and web page against a simulated coaster | Approved |
| [DR-0014](DR-0014-weighing-storage-led-input-clock-component-tests.md) | Test the weighing, storage, LED, input and clock tasks | Approved |
| [DR-0015](DR-0015-simulated-coaster-and-system-tests.md) | Run the whole application in a simulated coaster, and test days of use | Approved |
| [DR-0016](DR-0016-requirement-coverage-check.md) | Check in CI that every requirement has a test | Approved |
| [DR-0017](DR-0017-report-rejected-firmware.md) | Report a rejected firmware image as a failure in the host tools | Approved |
| [DR-0018](DR-0018-shorten-heap-status-text.md) | Shorten the heap status text so that it fits the display | Approved |
| [DR-0019](DR-0019-update-menu-library.md) | Update the menu library, and open the settings at the first item | Approved |
| [DR-0020](DR-0020-encoder-input-override.md) | Turn the encoder by overriding the chip's input, not by pulling its lines low | Approved |
| [DR-0021](DR-0021-ui-designs-and-ui-specification.md) | Show UI designs in decision records, and make the UI specification a grounding document | Approved |
| [DR-0022](DR-0022-retry-saving-the-monitoring-layout.md) | Keep the chosen monitoring layout and save it when there is room | Approved |
| [DR-0023](DR-0023-exchange-real-versions.md) | Exchange the versions of the bootloader and the firmware image | Approved |
| [DR-0024](DR-0024-require-a-firmware-file.md) | Require a firmware file in the command-line tool | Approved |
| [DR-0025](DR-0025-usb-test-image.md) | Build a test image that takes the test commands over USB | Approved |
| [DR-0026](DR-0026-show-information-in-web-log.md) | Show information messages in the web page log | Approved |
| [DR-0027](DR-0027-display-timeout-value-and-default.md) | Use the display timeout that the menu shows | Approved |
| [DR-0028](DR-0028-pass-on-drink-updates-in-every-state.md) | Pass on drink updates in every application state | Approved |
| [DR-0029](DR-0029-debounce-each-input-line.md) | Debounce each input line separately, and count only whole encoder steps | Approved |
| [DR-0030](DR-0030-start-without-the-display.md) | Free the display's data line at start-up, and limit how long a display write can take | Approved |
| [DR-0031](DR-0031-display-timeout-while-monitoring.md) | Let the display time out while monitoring | Approved |
| [DR-0032](DR-0032-wrap-message-text-correctly.md) | Wrap message text without losing characters, and centre it exactly | Approved |
| [DR-0033](DR-0033-number-layout-on-monitoring-and-target-screens.md) | Put the total's label on two lines on monitoring screen 1, and centre the target | Approved |
| [DR-0034](DR-0034-chunk-sizes-and-progress.md) | Refuse impossible chunk sizes and empty images, and count the chunks sent | Approved |
| [DR-0035](DR-0035-say-when-an-update-has-completed.md) | Say when an update from the command-line tool has completed | Approved |
| [DR-0036](DR-0036-start-the-new-day-first.md) | Start the new day before anything uses the total, and send the reset | Approved |
| [DR-0037](DR-0037-keep-reading-messages-after-a-scale-error.md) | Keep the drink monitor reading messages after a scale error | Approved |
| [DR-0038](DR-0038-refuse-bad-calibration-measurements.md) | Refuse bad calibration measurements and early button presses | Approved |
| [DR-0039](DR-0039-default-daily-target-time.md) | Use 21:00 as the daily target time until one is set | Approved |
| [DR-0040](DR-0040-connect-again-after-a-failed-upload.md) | Close the connection after a failed upload, so that the user can connect again | Approved |
| [DR-0041](DR-0041-default-for-a-timeout-that-is-not-an-option.md) | Use 30 minutes for a stored display timeout that is not an option | Approved |
| [DR-0042](DR-0042-refuse-large-images-and-restart-updates.md) | Refuse images that are too large, and let an interrupted update start again | Approved |
| [DR-0043](DR-0043-time-the-button-hold-by-the-clock.md) | Time the button hold at power-on by the clock, and draw the hold message once | Approved |
| [DR-0044](DR-0044-one-log-message-per-failure.md) | Show one message per failure in the web page log | Approved |
| [DR-0045](DR-0045-web-module-output-folder.md) | Build the web module into the folder that the web page loads it from | Approved |
| [DR-0046](DR-0046-restore-the-whole-days-total.md) | Restore the day's total from the log, and keep at least 28 days in it | Approved |
| [DR-0047](DR-0047-version-numbering.md) | Number releases as a package, and keep a version for each part | Approved |
| [DR-0048](DR-0048-one-unit-label-for-rates.md) | Use ml/hour as the unit label on every monitoring screen | Approved |
| [DR-0049](DR-0049-test-a-slow-answer-during-an-upload.md) | Test that a slow answer does not hang the web page upload | Approved |
| [DR-0050](DR-0050-show-scale-errors-on-the-leds.md) | Pulse the LEDs red while the monitoring screen shows a scale error | Approved |
| [DR-0051](DR-0051-report-a-scale-that-stops-answering.md) | Report a scale that stops answering, and ignore errors from before a request | Approved |
| [DR-0052](DR-0052-show-progress-when-monitoring-opens.md) | Show progress on the LEDs as soon as the monitoring screen opens | Approved |
| [DR-0053](DR-0053-faster-screen-redraw.md) | Run the display bus at 400 kHz, and do not drop redraws | Approved |
| [DR-0054](DR-0054-on-target-test-program.md) | Build the on-target test program, with the start-up test | Accepted |
| [DR-0055](DR-0055-smoother-leds-at-low-brightness.md) | Give the LEDs finer light steps, and light more of them in rotating patterns | Approved |
| [DR-0056](DR-0056-remove-the-wasm-watch-command.md) | Remove the wasm-watch command | Approved |
| [DR-0057](DR-0057-protocol-schema-number.md) | Exchange a schema number for the update protocol | Approved |
| [DR-0058](DR-0058-release-tag-of-the-built-commit.md) | Show a tag on the About screen only if it is the release tag of the built commit | Approved |
| [DR-0059](DR-0059-send-only-changed-rows.md) | Send only the changed rows of the screen | Approved |
| [DR-0060](DR-0060-default-for-an-option-index-out-of-range.md) | Return the default for a display timeout option index that is out of range | Approved |
| [DR-0061](DR-0061-survive-damaged-stored-values.md) | Use the default for an unknown target type, and leave out damaged log entries | Approved |
| [DR-0062](DR-0062-keep-an-error-log.md) | Keep an error log that the user can read on the coaster | Approved |
| [DR-0063](DR-0063-start-update-mode-from-the-menu.md) | Start update mode from the settings menu | Approved |
| [DR-0064](DR-0064-release-image-tests.md) | Test the release files on a coaster: identity, start-up, update mode and USB | Approved |
| [DR-0065](DR-0065-scale-calibration-and-drink-cycle-tests.md) | Test the scale, calibration and a drink cycle on a real coaster | Approved |
| [DR-0066](DR-0066-first-input-only-wakes-the-display.md) | Let the first input only wake the display | Approved |
| [DR-0067](DR-0067-start-without-the-clock-chip.md) | Free the clock chip's data line at start-up, and limit how long a clock transfer can take | Approved |
| [DR-0068](DR-0068-feature-roadmap.md) | Plan features as six themed releases, starting with totals you can trust | Approved |
| [DR-0069](DR-0069-screen-menu-and-settings-tests.md) | Test the screens, menu, settings and clock on a real coaster | Approved |
| [DR-0071](DR-0071-wait-for-a-fresh-scale-reading.md) | Read the scale only when a new result has just arrived | Approved |
| [DR-0072](DR-0072-rates-midnight-and-history-tests.md) | Test the rates, midnight and the history on a real coaster | Approved |
| [DR-0073](DR-0073-always-read-drink-monitor-messages.md) | Keep the drink monitor reading its messages at all times | Accepted |
| [DR-0075](DR-0075-align-the-heap.md) | Align the memory of the heap | Approved |
| [DR-0076](DR-0076-correct-the-timer-queue.md) | Update the timer queue library, so that the screen stays quick to react | Approved |
| [DR-0078](DR-0078-allow-a-lost-reply-at-update-mode.md) | Allow a lost reply to the click that starts update mode | Proposed |

## Status

```mermaid
stateDiagram-v2
    [*] --> Proposed
    Proposed --> Proposed: corrections
    Proposed --> Approved: developer approves
    Proposed --> Rejected: developer rejects
    Approved --> Superseded: a newer record replaces it
```

| Status | Meaning |
|---|---|
| Proposed | Waiting for the developer. Work on the change has not started |
| Approved | The developer agreed. The change can be made |
| Rejected | Not going ahead. Kept so that the reasons are not lost |
| Superseded | Replaced by a newer record, which it links to |
