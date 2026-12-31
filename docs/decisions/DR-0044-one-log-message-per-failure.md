# DR-0044: Show one message per failure in the web page log

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-31 |
| **Approved by** | *Name and date, once approved* |
| **Requirements** | HOST-03, HOST-04. Their status does not change |
| **Related** | Fixes [#68](https://github.com/paulhampson/smart-coaster-fw/issues/68), which was seen in [DR-0017](DR-0017-report-rejected-firmware.md). Follows [DR-0040](DR-0040-connect-again-after-a-failed-upload.md) |

## Context

When an upload fails, the web page shows the reason up to three times in its log. Each step that the error passes through
adds its own red line, and then passes the error on.

| Failure | Red lines now |
|---|---|
| The coaster rejects the image | 3: "Session handler error", "Error during read" and "Upload failed" |
| The coaster is unplugged while the page waits for it | 2: "Error during read" and "Upload failed" |
| Sending to the coaster fails | 2: "Error in get_bytes_to_send" and "Upload failed: Failed to get/send data" |
| The firmware file is empty | 2: "Session handler error" and "Upload failed" |
| The user chooses Disconnect during an upload | 2, although nothing failed. One reads "signal is aborted with undefined reason" |

The other errors on the page, such as a failed download or a port that does not open, are already shown once.

## Decision

Only the last step, `startUpload()`, adds an upload error to the log. The steps before it pass the error on and add nothing.

```mermaid
flowchart LR
    a["Handle a message<br/>from the coaster"] -- error --> d
    b["Read"] -- error --> d
    c["Send"] -- error --> d
    d{"Did the user choose<br/>Disconnect?"}
    d -- no --> e["Red line:<br/>Upload failed: reason"]
    d -- yes --> f["Debug message only"]
```

| Part of `index.html` | Change |
|---|---|
| Errors while handling a message, reading or sending | No longer logged there |
| Errors while sending | The reason is shown as it is, without "Failed to get/send data:" in front |
| Disconnect during an upload | No red lines. The reason becomes a debug message, which is hidden unless the user asks for it |
| Browser console | Gets each error once, with where it came from. Not after Disconnect |

The line that stays, "Upload failed" with the reason, keeps its wording. So does the blue line on how to try again.

## User interface

The pictures are the real page in a browser, joined to a simulated coaster. "After" uses a trial version of the change. Only
the log changes. The coaster's screen and LEDs and the command-line tool do not change.

### The coaster rejects the image

**Now:**

![Three red lines in the log give the same reason](../images/decisions/DR-0044-rejected-before.png)

**After:**

![One red line in the log: Upload failed, with the reason](../images/decisions/DR-0044-rejected-after.png)

Other failures look the same, with their own reason.

### The user chooses Disconnect during an upload

**Now:**

![Two red lines about an aborted signal, then a green line: Device disconnected](../images/decisions/DR-0044-disconnect-before.png)

**After:**

![No red lines. The log ends with a green line: Device disconnected](../images/decisions/DR-0044-disconnect-after.png)

## Why this option

- Every upload error already reaches `startUpload()`, so one place is enough, and new errors are covered too.
- "Upload failed" says what happened to the user. The other lines name parts of the program.
- Stopping an upload on purpose is not a failure, so it should not look like one.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | One failure looks like several |
| Make the extra lines debug messages | Shows in the log which step failed | The reason is still repeated when debug messages are shown. The console already says where the error came from |
| Skip a line if it repeats the reason of the one before | No change to the steps | Hides the cause instead of removing it. Could hide a second, real failure |
| Leave Disconnect as one red line, "Upload failed" | Smaller change | Tells the user that something failed when it did what they asked |

## Consequences

- Only `web-interface/index.html`, its tests and the UI specification change.
- The new page reaches users with the next `web-interface-v` tag.
- The firmware, the update protocol, stored data, dependencies and the command-line tool do not change.

## Benefits

- One failure gives one clear message.
- Less code in the upload loop.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A report from a user no longer shows which step failed | Certain, minor | The reason is still there. The browser console has the step |
| A real failure at the moment the user chooses Disconnect is not shown | Rare, minor | The user has already stopped the upload. The reason is in the debug messages |

## Verification

Tests are written first, and seen to fail. All are WEB tests. Each checks every red line in the log, not only that the
expected one is there.

| Test | Requirement | Checks |
|---|---|---|
| `reports a rejected image` | HOST-04 | One red line, with the reason |
| `reports a coaster that is unplugged` | HOST-04 | The same |
| `reports an empty file`, and the two for wrong requests from the coaster | HOST-03 | The same |
| New: `reports a failure to send` | HOST-03 | The same, and the line has no "Failed to get/send data" |
| `can disconnect from a coaster that has stopped reading` | HOST-03 | No red lines |
| New: `can disconnect while waiting for the coaster` | HOST-03 | No red lines |

**Not tested:** a real coaster. The change is only in what the page writes to its log.

## Changes to grounding documents

No change to the requirements, architecture or verification plan. Section 9.2 of the UI specification changes. Applied after
approval.

````diff
--- a/docs/UI_SPECIFICATION.md
+++ b/docs/UI_SPECIFICATION.md
@@ 9.2 Web page @@
-After a failed upload, the log says "To try again, restart the coaster in update mode, then connect again". The firmware
-file stays loaded.
+A failed upload adds one error to the log, "Upload failed:" with the reason. Then the log says "To try again, restart the
+coaster in update mode, then connect again". The firmware file stays loaded. If the user chooses Disconnect during an
+upload, the log shows no error.
````
