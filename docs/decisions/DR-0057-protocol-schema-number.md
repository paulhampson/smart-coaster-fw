# DR-0057: Exchange a schema number for the update protocol

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | New: BOOT-13 and HOST-08 |
| **Related** | [#103](https://github.com/paulhampson/smart-coaster-fw/issues/103). Builds on [DR-0042](DR-0042-refuse-large-images-and-restart-updates.md), which made the exact bytes of `Hello` matter, and [DR-0047](DR-0047-version-numbering.md) |

## Context

Coasters in use keep their old bootloader, while the command-line tool and the web page change. Neither side can tell
what the other understands:

- `HelloResp` holds the mode and the bootloader's version. Bootloaders up to release v2026.1.0 give 0.0.0.
- The protocol has already changed since that release. `Goodbye` has a new reason, and `Hello` can restart an update.
- A tool that gets a message it does not know shows a decoding error. That does not help the user.

What limits the choice:

- Released bootloaders and tools must keep working with new ones. All of them use the same messages, in releases v0.3.0
  to v2026.1.0.
- `Hello` must keep its six bytes. The bootloader looks for exactly those to notice a restart (DR-0042).

**Tried on a computer on 2026-12-31,** with a trial version of this change and a simulated coaster: the released
command-line tools of v0.3.0 and v2026.1.0 each installed an image, although `HelloResp` held the extra number.

## Decision

Each side sends one whole number, the **schema number** of the update protocol that it uses. It is 2 from this change on.
A missing number means 1, the protocol as released up to v2026.1.0.

```mermaid
sequenceDiagram
    participant H as Host tool
    participant B as Bootloader
    H->>B: Hello (the same six bytes as before)
    B->>H: HelloResp(mode, version, schema number)
    Note over H: No number means 1
    H->>B: ReadyToDownload(size, version, hash, schema number)
    Note over B: No number means 1
    Note over H,B: The update goes on, whatever the numbers are
```

The answers to the points in the issue:

| Point | Answer |
|---|---|
| Where the number goes | A new optional last field in `HelloResp` |
| What a missing number means | 1, the protocol as released |
| Whether the host sends its number | Yes, as a new optional last field in `ReadyToDownload`. `Hello` does not change |
| What each side does when the numbers differ | The update goes on. See the next table |
| When the number goes up | With every change that the other side could notice. See the rules below |

**When the numbers differ:**

| | The other side is older | The other side is newer |
|---|---|---|
| **Host tool** | Uses only what the coaster's number covers. Says nothing to the user, who cannot update a bootloader over USB | Goes on. If the coaster then sends a message that the tool does not know or expect, the tool says that a newer tool is needed |
| **Bootloader** | Uses only what the host's number covers, if there is a choice | Goes on. The host does the adapting |

Today nothing needs adapting. The bootloader has no better way to refuse a large image from a released tool than the new
reason, which that tool shows as a decoding error (DR-0042).

Both numbers are logged: by the bootloader in its debug log, and by the host tools as a debug message.

**Rules for later changes:**

1. The number goes up by one, in the same pull request, for each new message, field or value, and for new behaviour that
   the other side can see. It does not go up for a change that the other side cannot notice.
2. Changes only add. Existing messages and fields keep their number, type and meaning.
3. New fields are optional and go at the end, and the receiver decides what a missing one means.
4. `Hello` keeps its bytes. `HelloResp` must stay readable by every released tool, because the bootloader sends it before
   it knows the host's number.
5. A list in the architecture says what each number added.

**In the code:**

| Part | Change |
|---|---|
| `smartcoaster-messages` | The two optional fields. Constants for the present number and for 1. A function that turns a missing number into 1 |
| `smartcoaster-bootloader-core` | Sends its number, and logs the host's |
| `smartcoaster-host-core` | Sends its number, and remembers the coaster's. A new error, used instead of "decoding error" and "unexpected message" when the coaster's number is higher |
| Command-line tool, web page module | The text for that error |

## User interface

The coaster's screens and LEDs do not change. An update that works looks the same as before.

Nothing below can happen yet, because no bootloader has a higher number than 2. The outputs come from the real tools with
a trial version of this change, and a simulated coaster that gives the number 3 and then an unknown reason in `Goodbye`.

### Command-line tool, when a newer coaster sends something unknown

Now, with exit code 1:

```text
Initiating contact with device
[2026-12-31T15:11:38.703Z ERROR firmware_loader_cli] Session handler error: FramingError(DecodingError)
Error: Custom { kind: Other, error: "Session error: FramingError(DecodingError)" }
```

After, with exit code 1:

```text
Initiating contact with device
Error: Custom { kind: Other, error: "The coaster has a newer bootloader than this tool knows. Download the latest version of the tool, and try again." }
```

### Command-line tool, with `--log-level debug`

One new line in every update, after "Initiating contact with device":

```text
[2026-12-31T15:11:38.707Z DEBUG smartcoaster_host_core] Update protocol: coaster 3, this tool 2
```

The web page writes the same line to the browser's console, not to its log.

### Web page, when a newer coaster sends something unknown

Now:

![Status Upload Failed. The log says: Upload failed: Framing error: DecodingError](../images/decisions/DR-0057-before.png)

After:

![Status Upload Failed. The log says: Upload failed: The coaster has a newer bootloader than this page knows. Reload the page, and try again](../images/decisions/DR-0057-after.png)

## Why this option

- Released bootloaders and tools skip fields that they do not know, so nothing in use stops working.
- An update is never refused because of a number. A coaster cannot be locked out of updates by an old or new tool.
- Users get advice that they can follow, but only when something has really gone wrong.
- The numbers are known before any chunk is sent, so later changes can use them.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | Tools cannot adapt to coasters in use, and unknown messages give errors that do not help |
| Put the host's number in `Hello` | The bootloader knows it before it answers | Released bootloaders accept it, but new ones would have to recognise a restart in another way. DR-0042 relies on the exact bytes |
| Only the coaster sends a number | Smaller change | A later bootloader could not tell what an old tool understands |
| Use the version numbers of the bootloader and tool | No new field | Released bootloaders give 0.0.0, and the host sends the version of the image, not its own. Each side would need a list of versions |
| Refuse to update when the numbers differ | Simple | Most differences do no harm. It would block updates that work |
| Warn whenever the coaster is newer | The user hears early | The update normally works, so the warning would worry users for nothing |
| Two numbers, for changes that break old versions and those that do not | Room for a change that breaks old versions | Such a change is ruled out, because bootloaders in use cannot be updated over USB |
| A list of features instead of a number | Exact | More bytes and code, for a protocol that changes in one line |

## Consequences

- `HelloResp` and `ReadyToDownload` each grow by one byte.
- Each later change to the protocol must raise the number. A reviewer has to notice this, because no check can.
- Bootloaders built from `main` since v2026.1.0 send no number, so they count as 1. They work as before.
- The new bootloader reaches only new coasters, or those updated with a debug probe.
- Stored data and dependencies do not change.
- The versions of the parts do not change, because this is not a release.

## Benefits

- Later changes to the protocol can be made safely, with coasters and tools of different ages.
- A user with an old tool is told what to do.
- Tests show that released tools and bootloaders work with new ones.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A released bootloader or tool does not accept the extra field | Very unlikely, serious | Tests use the released code. The released tool is tried with the new bootloader on the test coaster, and the new tool with the released bootloader |
| Someone changes the protocol and forgets the number | Likely at some time, minor | The rules are in the architecture's guide to changing the protocol |
| Damaged data from a newer coaster is reported as "newer bootloader" | Very unlikely, minor | USB checks its data. A newer tool then shows the real error |

## Verification

Tests are written first, and seen to fail.

**The released code in the tests.** `smartcoaster-bootloader-core/tests` gets a copy of the messages, host session and
download loop of release v2026.1.0. Only the imports, the USB types, the display and the logging are changed. Linking the
tag as a dependency would avoid the copy of the messages and host session. But every build of the project would then fetch
the repository again, and the download loop cannot be used that way, because it is tied to the RP2040.

**Existing tests that change.** Approving this record approves these changes:

| Test | Change |
|---|---|
| `the_coaster_sends_the_same_bytes_as_released_bootloaders` | `HelloResp` ends with the schema number. The other messages stay the same. The new name is `the_coaster_sends_the_bytes_that_released_tools_expect` |
| `the_bootloader_and_the_image_give_their_versions` | `HelloResp` ends with the schema number |

**New tests:**

| Test | Requirement |
|---|---|
| **UT-MSG:** the bytes of both messages with a number. A message without one is read as 1 | BOOT-13 |
| **UT-HOST:** the tool sends its number. It accepts a coaster with no number, the same, a lower and a higher one | BOOT-13 |
| **UT-HOST:** unknown and unexpected messages give the new error if the coaster's number is higher, and the present errors if not | HOST-08 |
| **XFR:** the released host session installs images with the new download loop, also after a damaged chunk. It stops with an error if its image is too large | BOOT-13 |
| **XFR:** the new host session installs images with the released download loop, also after a damaged chunk. A wrong hash is reported | BOOT-13 |
| **XFR:** the new download loop accepts a host with no number and one with a higher number | BOOT-13 |
| **CLI and WEB:** the messages above. The debug line is shown only when asked for | HOST-08, BOOT-13 |

**On the test coaster,** before this is merged: an update with the released command-line tool and the new bootloader, with
the new tool and the released bootloader, and with both new. Then the known-good firmware is put back.

**Not tested:** the web page with a real coaster, and the command-line tool on Windows and macOS.

## Changes to grounding documents

Applied after approval.

````diff
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
@@ 9. Bootloader and firmware update @@
+| BOOT-13 | The bootloader and host shall tell each other the schema number of the update protocol that they use. Each shall complete an update with any released version of the other. | Implemented | `smartcoaster-messages/src`, `firmware_download.rs`, `smartcoaster-host-core/src`. Bootloaders and tools up to release v2026.1.0 send no number, which means 1. |
@@ 10. Host update tools @@
+| HOST-08 | If the device uses a newer update protocol and sends a message that the host tool does not know, the tool shall say that a newer tool is needed. | Implemented | `smartcoaster-host-core/src`, `firmware-loader-cli/src` |
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ 8.3 Update protocol, in the diagram @@
-    B->>H: HelloResp(mode, bootloader version)
+    B->>H: HelloResp(mode, bootloader version, schema number)
     H->>H: Calculate Ascon-Hash256 of the image, and read its version
-    H->>B: ReadyToDownload(size, image version, hash)
+    H->>B: ReadyToDownload(size, image version, hash, schema number)
@@ 8.4 Message format @@
-| `HelloResp` | Device to host | General 1 | Mode, version | 13 to 25 |
-| `ReadyToDownload` | Host to device | Bootloader 0 | Size, version, hash (32 bytes) | About 50 to 90 |
+| `HelloResp` | Device to host | General 1 | Mode, version, schema number | 13 to 28 |
+| `ReadyToDownload` | Host to device | Bootloader 0 | Size, version, hash (32 bytes), schema number | About 50 to 95 |
@@ 8.4 Message format, after "Versions" @@
+- **Schema number:** says which update protocol the sender uses. A missing number means 1. An update goes on whatever the
+  numbers are, and each side uses only what the other's number covers. If the coaster's number is higher than the host's,
+  the host session reports an unknown or unexpected message as "newer bootloader".
+
+  | Number | Used by | What it added |
+  |---|---|---|
+  | 1 | Releases v0.3.0 to v2026.1.0, which do not send it | |
+  | 2 | Later ones | The schema number, the version suffix, `Goodbye(ImageTooLarge)`, and `Hello` at any time to start again |
@@ Change the update protocol @@
-1. Change the types in `smartcoaster-messages`. Add new variants and fields with new numbers.
+1. Change the types in `smartcoaster-messages`. Only add: new variants and fields get new numbers, and new fields are
+   optional and go at the end. `Hello` keeps its bytes, and every released tool must still be able to read `HelloResp`.
+   Raise the schema number by one if the other side can notice the change, and add it to the list in section 8.4.
@@ Change the update protocol @@
 3. Remember that coasters keep their old bootloader. Updates over USB replace only the application, so host tools must
-   still work with released bootloaders.
+   still work with released bootloaders. The transfer tests check this with a copy of the released code.
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ 3.5, XFR @@
-host stopped at each byte, then a new session; new firmware
+host stopped at each byte, then a new session; released host session and released download loop, each with the new other side; new firmware
@@ 3.5, CLI and WEB, both rows @@
-coaster that does not answer;
+coaster that does not answer; coaster with a newer protocol;
@@ 9. Requirement coverage @@
 | BOOT-12 | XFR, WEB | RT-06 |
+| BOOT-13 | UT-MSG, UT-HOST, XFR, CLI | RT-04 |
@@ 9. Requirement coverage @@
 | HOST-07 | UT-HOST, CLI, WEB | - |
+| HOST-08 | UT-HOST, CLI, WEB | - |
--- a/docs/UI_SPECIFICATION.md
+++ b/docs/UI_SPECIFICATION.md
@@ 9.2 Web page, at the end @@
+If the coaster has a newer bootloader and sends something that the page does not know, the upload fails with "The coaster
+has a newer bootloader than this page knows. Reload the page, and try again."
@@ 9.3 Command-line tool, at the end @@
+If the coaster has a newer bootloader and sends something that the tool does not know, it stops with the message "The
+coaster has a newer bootloader than this tool knows. Download the latest version of the tool, and try again." and exit
+code 1.
````
