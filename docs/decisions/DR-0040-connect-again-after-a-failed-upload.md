# DR-0040: Close the connection after a failed upload, so that the user can connect again

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | HOST-03. Its status does not change |
| **Related** | Fixes [#52](https://github.com/paulhampson/smart-coaster-fw/issues/52). Not fixed here: [#47](https://github.com/paulhampson/smart-coaster-fw/issues/47), [#68](https://github.com/paulhampson/smart-coaster-fw/issues/68). Tests from [DR-0013](DR-0013-host-tool-tests.md) |

## Context

If the coaster is unplugged during an update, the web page shows "Upload Failed". **Connect and Upload to Device** stays
disabled. **Disconnect** gives an error and changes nothing. The user has to reload the page, and nothing says so.

The page closes the connection in three steps: the reader, the writer, then the port. After a lost connection the first
step fails, so the rest is skipped, and so is the code that enables the button.

Reading the code showed two related faults:

- **Disconnect can wait for ever.** Closing the writer waits for the message being sent. If the coaster has stopped
  reading, that never ends.
- **Every failed upload leaves the page connected.** After a rejected image or an empty file, the user must also choose
  Disconnect before trying again.

## Decision

After any failed upload, the page closes the connection itself. Each step of closing is tried, even if one before it
failed. Then the buttons are as they were before connecting.

```mermaid
flowchart TD
    f["Upload fails"] --> s["Status: Upload Failed"] --> c
    d["User chooses Disconnect"] --> c
    u["Upload completes"] --> c
    x["Connecting fails"] --> c
    c["Close reader, writer and port.<br/>Carry on if a step fails"] --> b["Enable Connect and the file choice.<br/>Disable Disconnect"]
```

| Part of `index.html` | Change |
|---|---|
| Closing | One function for all four cases. An error in a step becomes a debug message. The writer is aborted, not closed, so that it does not wait for a message that is stuck |
| Failed upload | Closes the connection. The status stays "Upload Failed". One more line in the log says how to try again |
| Disconnect | Works as today when nothing is wrong. "Disconnection error" is no longer shown |

The new line, in blue, is:

> To try again, restart the coaster in update mode, then connect again

It asks for a restart because the coaster needs one after almost every failure. It starts normally after being unplugged or
rejecting an image. If a transfer stops part-way, it does not accept a new one until it is restarted (#47).

The firmware file stays loaded, so the user does not have to choose it again.

## User interface

Both pictures are the real page in a browser, joined to a simulated coaster that is unplugged part-way. "After" uses a trial
version of the change. The coaster's screen and LEDs and the command-line tool do not change.

**Now,** after also choosing Disconnect. Connect is disabled:

![Upload Failed. Connect is disabled, and the log ends with a red Disconnection error](../images/decisions/DR-0040-before.png)

**After,** with nothing chosen. Connect is enabled, and the last line says how to try again:

![Upload Failed. Connect is enabled, and the log ends with a blue line that says how to try again](../images/decisions/DR-0040-after.png)

Other failures end in the same way, with their own reason in red. If the user chooses Disconnect during an upload, the status
ends as "Disconnected", as today, and the new line is not shown.

## Why this option

- The user can try again at once, and is told how.
- After a failure, there is nothing useful to do with the old connection.
- One function closes the connection in every case, so no case can leave the buttons wrong.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | The user must guess that the page needs a reload |
| Only make Disconnect work after a lost connection | Smaller change. No new text | The user must still find out that Disconnect comes first, although the coaster is already gone |
| Tell the user to reload the page | Very small change | The firmware file must be chosen again, and the log is lost |
| Connect again by itself when the coaster is plugged in | Fewest steps | The coaster must be in update mode, which needs the user. An upload could start when it is not expected |
| Also fix #47 and #68 | Fewer steps | Separate faults. #47 also concerns the bootloader, and #68 the messages of every error |

## Consequences

- Only `web-interface/index.html`, its tests and the UI specification change.
- The new page reaches users with the next `web-interface-v` tag.
- The firmware, the update protocol, stored data, dependencies and the command-line tool do not change.

## Benefits

- A lost connection no longer needs a reload.
- Trying again after any failed upload takes one step fewer.
- Disconnect works even if the coaster has stopped reading.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A real browser and coaster behave differently from the fake port in the tests | Possible, moderate | The fake port follows the Web Serial specification. The verification plan already has a manual check for each web page release |
| Aborting the writer after a complete upload throws away data that the coaster needs | Very unlikely, serious | By then the coaster has received everything and said goodbye |
| The advice to restart is not needed after an empty file, because nothing was sent | Certain, minor | A restart does no harm there |

## Verification

Tests are written first, and seen to fail. All are WEB tests for HOST-03.

| Test | Checks |
|---|---|
| `can connect again after the coaster is unplugged` | Its expected-failure mark goes. It no longer chooses Disconnect. It also checks the new line, then connects to a restarted coaster and installs the same file |
| `can connect again after a rejected image` | Connect is enabled, and the port opens again |
| `can disconnect from a coaster that has stopped reading` | Disconnect ends with the status "Disconnected", and Connect is enabled |

The simulated coaster in the tests gets two new abilities: to be plugged in again, and to stop reading.

**Not tested:** a real coaster. Update mode needs the button held while the power is turned on, and the bench cannot switch
the power yet.

## Changes to grounding documents

No change to the requirements, architecture or verification plan. Section 9.2 of the UI specification changes. Applied after
approval.

````diff
--- a/docs/UI_SPECIFICATION.md
+++ b/docs/UI_SPECIFICATION.md
@@ 9.2 Web page @@
-| `Upload Failed` | The upload stopped. Choose Disconnect before trying again. |
+| `Upload Failed` | The upload stopped, and the connection is closed. The user can connect again. |
@@ 9.2 Web page @@
 error to the log. An upload stops with an error after 120 s.
 
+After a failed upload, the log says "To try again, restart the coaster in update mode, then connect again". The firmware
+file stays loaded.
+
````
