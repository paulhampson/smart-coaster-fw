# DR-0035: Say when an update from the command-line tool has completed

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | HOST-04 changes from Partial to Implemented |
| **Related** | Fixes [#50](https://github.com/paulhampson/smart-coaster-fw/issues/50). Not fixed here: [#51](https://github.com/paulhampson/smart-coaster-fw/issues/51). Follows [DR-0017](DR-0017-report-rejected-firmware.md). Test from [DR-0013](DR-0013-host-tool-tests.md) |

## Context

When the coaster accepts an image, the command-line tool removes its progress bar and exits with code 0. It says nothing.
The user has to guess whether the update worked, and is not told to wait while the coaster installs it.

The tool does have a message for this. It is printed only if the coaster sends more data after its goodbye, and the
coaster does not. The main loop stops as soon as the session has ended, before it gets to the message.

One test already shows the fault, marked as an expected failure.

## Decision

The tool removes the progress bar and prints the message that it already has, after the main loop. Every successful
transfer ends there, whether or not more data follows the goodbye.

```mermaid
flowchart LR
    g["Goodbye:<br/>installing new firmware"] --> l["Main loop ends"]
    l --> b["Remove the progress bar"] --> m["Print the message"] --> z["Exit code 0"]
    r["Image rejected, or<br/>any other error"] --> e["Error, exit code 1.<br/>No completion message"]
```

The bar must go first. The bar and the message are written separately, and the bar leaves the cursor at the end of its
line. A trial without this step put the message on the same line as the bar.

Only `firmware-loader-cli/src/main.rs` changes.

## User interface

Only the last line of the command-line tool's output changes, and only after a successful transfer. The exit code is 0
now and after.

**Now:**

```text
Starting SmartCoaster Firmware Loader
Available serial ports:
  - /dev/ttyS0
Connected to serial port
Loading firmware data from file
Initiating contact with device
```

**After:**

```text
Starting SmartCoaster Firmware Loader
Available serial ports:
  - /dev/ttyS0
Connected to serial port
Loading firmware data from file
Initiating contact with device
Firmware transfer completed - please wait for device to load firmware and boot
```

During the transfer, the progress bar is below "Initiating contact with device", as it is today. It is removed at the end,
also as today, and the message takes its place.

## Why this option

- It is a small change, and uses the wording that was written for this moment. The web page says the same.
- There is one place for the end of a successful transfer, so the message cannot be missed again.
- A rejected image never gets there, because it leaves the loop with an error.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | Users cannot tell that the update worked |
| Print the message, and leave the bar alone | One line less | On a terminal, the message is on the same line as the bar |
| Keep the finished bar above the message | The user can still see how much was sent | The library fills the bar when it finishes, which would hide #51 in this tool without fixing its cause. It can be looked at again with #51 |
| Take away the check that ends the loop, so that the old message is reached | Less code | The old message needs more data from the coaster, which never comes. The tool would wait for ever |
| Wait until the coaster has started again, then report that | Proves that the new firmware runs | The tool would have to find the coaster again after it restarts, and check its version. That is a new feature |

## Consequences

- The tool prints one more line to standard output after a successful transfer. Exit codes do not change.
- HOST-04 is complete, for both the command-line tool and the web page.
- The progress bar still stops one chunk short before it is removed. That is #51.
- The firmware, the update protocol, the web page and stored data do not change. There is no new dependency.

## Benefits

- Users know that the transfer worked, and that they should wait.
- The mark for the known bug goes, so the test protects the fix from now on.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The user reads the message as "the new firmware is running" | Unlikely, minor. The coaster has checked the image, but still has to install it | The message says to wait for the device to load the firmware |
| A script compares the whole output of the tool | Unlikely, minor | None. The exit code is the same |
| The coaster restarts before the computer has read the goodbye, so the message is not shown | Possible, minor. Not made worse by this change | RT-04 checks an update of a real coaster |

## Verification

The mark for #50 is removed and the new checks are added first, and the tests for the message are seen to fail. Then the
code is changed.

| Test | Requirement |
|---|---|
| **CLI:** `says_that_the_transfer_completed` also checks for the whole message, as the last line, and exit code 0 | HOST-04 |
| **CLI, new:** with the output on a terminal, the progress bar is removed before the message is shown | HOST-04 |
| **CLI:** `reports_a_rejected_image` and `reports_a_coaster_that_is_unplugged` also check that the message is not shown. These checks pass before the change too | HOST-04 |

**Not tested:** Windows and macOS, where CI only builds the tool, and a real coaster. RT-04 covers a real coaster when the
on-target tests exist.

## Changes to grounding documents

The architecture and the verification plan do not change. Applied after approval.

````diff
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
-| HOST-04 | The host tools shall report whether the device accepted the firmware. | Partial | A rejected image is reported. The command-line tool says nothing when the image is accepted. See [#50](https://github.com/paulhampson/smart-coaster-fw/issues/50). |
+| HOST-04 | The host tools shall report whether the device accepted the firmware. | Implemented | `firmware-loader-cli/src`, `web-interface/index.html` |
--- a/docs/UI_SPECIFICATION.md
+++ b/docs/UI_SPECIFICATION.md
@@ 9.3 Command-line tool @@
 It shows a progress bar with the chunk count and time left.
 
+When the coaster has accepted the image, the bar is removed and the tool says "Firmware transfer completed - please wait
+for device to load firmware and boot", with exit code 0.
+
 If the firmware file is left out, it stops before it opens a port, with the message "No firmware file path provided" and
 exit code 1.
````
