# DR-0017: Report a rejected firmware image as a failure in the host tools

| | |
|---|---|
| **Status** | Approved. The section "What users will see" was added later, and is proposed |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Requirements** | HOST-04 stays Partial, with a different reason |
| **Related** | Fixes [#10](https://github.com/paulhampson/smart-coaster-fw/issues/10). Not fixed here: [#50](https://github.com/paulhampson/smart-coaster-fw/issues/50), [#52](https://github.com/paulhampson/smart-coaster-fw/issues/52). Tests from [DR-0007](DR-0007-unit-tests-in-ci.md) and [DR-0013](DR-0013-host-tool-tests.md) |

## Context

At the end of an update, the bootloader compares the hash of the image it received with the hash it was promised. If they
differ, it keeps the old firmware and sends `Goodbye(DownloadHashMismatch)`.

The host session does not look at the reason in `Goodbye`. It ends as if all went well. The command-line tool then exits
with code 0, and the web page shows "Firmware transfer completed" and "Complete". The user believes that the coaster was
updated, when it was not.

A second fault hides behind this one. The web page module gives its errors to the page as plain strings, but the page
shows `err.message`, which a string does not have. Any session error is therefore shown as "Upload failed: undefined".

Three tests already show the fault, marked as expected failures: one each for the session, the command-line tool and the
web page.

## Decision

The host session returns a new error, `SessionHandlerError::ImageRejected`, when the reason is `DownloadHashMismatch`. Only
`InstallingNewFirmware` ends the session as a success.

```mermaid
flowchart LR
    g["Goodbye received"] --> r{"Reason"}
    r -- InstallingNewFirmware --> d["Session is Done"] --> ok["Tools finish as they do today"]
    r -- DownloadHashMismatch --> e["ImageRejected error"]
    e --> c["Command-line tool:<br/>message, exit code 1"]
    e --> w["Web page:<br/>message, status 'Upload Failed'"]
```

| Part | Change |
|---|---|
| `smartcoaster-messages` | The reason in `Goodbye` can be read from outside the crate. The bytes sent do not change |
| `smartcoaster-host-core` | The new error. The check of the reason names every reason, so a reason added later does not compile until someone decides what it means |
| Web page module | Errors are given to the page as JavaScript `Error` objects, so that their text is shown |
| Command-line tool | Shows the message below, and exits with code 1 |
| `index.html` | No change. It already shows errors, once they have a text |

Both tools say: "The coaster rejected the firmware because it arrived damaged. It keeps its old firmware."

### What users will see

*Added on 2026-12-30, after approval. Proposed: waiting for the developer. The decision above has not changed.*

**Web page,** after a simulated coaster rejected the image. Today the status is "Complete" and the log says "Firmware
transfer completed".

![The web page with the status Upload Failed, and the reason in red in the log](images/DR-0017-web-page.png)

The reason appears three times, because the page already logs every error at three steps. This change leaves that as it is.
The progress stops at 11/12 because of [#51](https://github.com/paulhampson/smart-coaster-fw/issues/51).

**Command-line tool,** with exit code 1. Today the last line is missing, and the exit code is 0.

```text
Starting SmartCoaster Firmware Loader
Available serial ports:
  - /dev/ttyS0
Connected to serial port
Loading firmware data from file
Initiating contact with device
Error: Custom { kind: Other, error: "The coaster rejected the firmware because it arrived damaged. It keeps its old firmware." }
```

The text around the message is how the tool already shows every error.

## Why this option

- Both tools already stop and report when the session gives an error, so neither can miss a rejection.
- The fix is in the code that they share.
- The existing tests expect it.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | Users believe that a failed update worked |
| End the session normally, and offer the reason through a new function | The end of a session is not an error | Each tool must remember to ask. Forgetting to look at the reason is the fault being fixed |
| Put the reason inside the error, as in `Rejected(reason)` | Later reasons need no new error | The error could then hold `InstallingNewFirmware`, which makes no sense. There is only one reason to reject today |
| Send the image again automatically | The user may not need to act | The coaster leaves update mode after a rejection, so the user must start again there |
| Also fix #50 and #52 | Fewer steps | They are separate faults with their own tests and decisions |

## Consequences

- Scripts that call the command-line tool now get exit code 1 when the coaster rejects the image.
- The web page shows a real message for every session error, not only for a rejection.
- After a rejection, the page stays connected, as after any failed upload. The coaster restarts, so the user may have to
  reload the page to try again. That is #52.
- The command-line tool still says nothing when the image is accepted. That is #50, and is why HOST-04 stays Partial.
- The firmware, the bytes of the protocol and stored data do not change. Bootloaders in use already send the reason, so
  the fix works with them.

## Benefits

- Users find out that an update failed, and can try again.
- The marks for the known bug go, so the three tests protect the fix from now on.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The coaster restarts before the computer has read the last message, so a rejection shows as a lost connection, or the command-line tool keeps waiting | Possible, minor. Not made worse by this change | RT-05 checks a damaged image on a real coaster |
| Code outside this repository matches on every `SessionHandlerError` and no longer compiles | Unlikely, minor | None. The crate is used only here |

## Verification

The marks for #10 are removed first, and the tests are seen to fail. Then the code is changed.

| Test | Requirement |
|---|---|
| **UT-HOST:** `a_rejected_image_is_an_error` now expects exactly `ImageRejected` | HOST-04 |
| **CLI:** `reports_a_rejected_image` also checks for exit code 1 and the message | HOST-04 |
| **WEB:** `reports a rejected image` also checks for the message and the "Upload Failed" status | HOST-04 |

**Not tested:** a real coaster. The bench job that exists today runs the test firmware, and does not send an image through
the bootloader. RT-05 covers it when the on-target tests exist.

## Changes to grounding documents

No requirement text changes. The verification plan does not change. Applied after approval.

````diff
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
-| HOST-04 | The host tools shall report whether the device accepted the firmware. | Partial | A rejected image is treated as a success. See [#10](https://github.com/paulhampson/smart-coaster-fw/issues/10). |
+| HOST-04 | The host tools shall report whether the device accepted the firmware. | Partial | A rejected image is reported. The command-line tool says nothing when the image is accepted. See [#50](https://github.com/paulhampson/smart-coaster-fw/issues/50). |
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ 8.5 Session states @@
-        ChunkTransfer --> Done: Goodbye
+        ChunkTransfer --> Done: Goodbye(InstallingNewFirmware)
         Done --> [*]
     }
 ```
 
+Any other `Goodbye` means that the bootloader rejected the image. The host session then gives an error, as it does for an
+unexpected message, and both tools report that the update failed.
+
````
