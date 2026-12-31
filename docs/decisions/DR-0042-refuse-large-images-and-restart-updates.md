# DR-0042: Refuse images that are too large, and let an interrupted update start again

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | BOOT-10 changes from Planned to Implemented. New: BOOT-12, HOST-06 and HOST-07 |
| **Related** | Fixes [#46](https://github.com/paulhampson/smart-coaster-fw/issues/46) and [#47](https://github.com/paulhampson/smart-coaster-fw/issues/47). Tests from [DR-0011](DR-0011-testable-download-loop.md) and [DR-0013](DR-0013-host-tool-tests.md). Follows [DR-0034](DR-0034-chunk-sizes-and-progress.md). The proposed DR-0040 changes the same web page |

## Context

**An image that is too large (#46).** The coaster has 2 MB for the application, and 4 KB more for an incoming image. It
checks only that the incoming image fits. An image that is up to 4 KB too large is accepted, and installed with its end
missing. A larger one makes the coaster reset part-way.

**An update that is interrupted (#47).** If the tool or web page is stopped during an update, the coaster goes on
waiting for the next chunk. It ignores `Hello`, so a new update cannot start. The new session waits for ever in the
command-line tool, and for 120 s in the web page. Nothing says that the coaster must be turned off and on.

Looking into #47 showed three more things that a fix must deal with:

| Finding | Effect on a new session |
|---|---|
| The coaster's last request can still be waiting in its USB hardware | It arrives before the answer to `Hello`. Today it is an error |
| The old session can stop in the middle of a message | The coaster takes the new `Hello` for the rest of that message |
| The flash code does not erase the block that it erased last | If at most 16 chunks had arrived, new data is written over old data. The image is then rejected |

Coasters in use keep their old bootloader. For them, only the host tools can help.

**Measured on the test coaster on 2026-12-31,** with the bootloader of release v2026.1.0 and its application as the image.
Each value was measured once, except the restart, which was tried after 5 and after 40 chunks:

| Measured | Result |
|---|---|
| Restarting the host part-way | No answer to `Hello` within 5 s, both times. The end of an old request arrived first, without its first two bytes |
| All 816 chunks of the image | 100 s |
| Longest wait for a request during the transfer | 0.23 s |
| Silence after the last chunk, when the image is rejected | 24 s |

So a rejected image takes about 124 s. The web page stops every update after 120 s, whether or not the coaster still
answers. It would not report the rejection, and an image that is a fifth larger could not be installed from the page at all.

## Decision

Both ends check the size. The bootloader starts again on `Hello` at any time. The host tools stop when the coaster is
silent for too long, and say what to do.

```mermaid
flowchart TD
    subgraph host["Host tools: work with every bootloader"]
        f{"File over 2 MB?"} -- yes --> fe["Error, before anything<br/>is sent"]
        f -- no --> h["Send Hello"]
        h --> a{"Answer in time?"}
        a -- no --> ae["Error: turn the coaster<br/>off and on, and try again"]
        a -- yes --> t["Update as today"]
    end
    subgraph boot["New bootloaders"]
        w["Hello, at any time"] --> s["Forget the earlier transfer.<br/>Answer HelloResp"]
        s --> r{"Announced size<br/>fits?"}
        r -- no --> g["Goodbye: image too large.<br/>Wait for another Hello"]
        r -- yes --> c["Ask for chunk 0"]
    end
    h -.-> w
```

| Part | Change |
|---|---|
| `smartcoaster-messages` | A new reason for `Goodbye`, `ImageTooLarge`. The largest image size, 2 MB |
| `smartcoaster-bootloader-core` | Compares the announced size with the application's flash, before it asks for a chunk. Looks for the six bytes of `Hello` at every position, also inside an unfinished message. Starts each transfer with a new flash updater, so that every block is erased |
| `smartcoaster-bootloader` | Passes the size of the application's flash, from the linker file |
| `smartcoaster-host-core` | Refuses a file over 2 MB before it sends `Hello`. Skips everything that arrives before the answer to `Hello`, and a second answer. Gives the time limits and the message |
| Command-line tool, `index.html` | Apply the time limits |

**`Hello` cannot be mistaken for data.** In every other message from the host, a data byte of 24 or more has another
byte in front of it. The six bytes of `Hello` therefore never appear together there.

**Time limits,** counted from the last bytes that arrived:

| When | Limit | Why |
|---|---|---|
| After the last chunk | 120 s | A coaster that rejects the image first erases 2 MB of flash. That took 24 s, and slows down as flash wears |
| At any other time | 10 s | The longest wait measured was 0.23 s |

The web page loses its limit of 120 s for a whole update. These limits replace it.

## User interface

The pictures and texts come from the real tools with a simulated coaster. "After" uses a trial version of the change.

### Coaster

There is no new screen, and the LEDs do not change. When an update starts again part-way, the coaster shows its present
"Waiting" screen until the first chunk arrives. It also shows this screen after it refuses an image as too large.

![Waiting for new firmware transfer. Firmware loader can be started.](../images/ui/boot-3.png)

### Web page, when the coaster does not answer

Now, until 120 s have passed. The log then says "Upload timeout - no response from device":

![Status Uploading. The last line in the log is: Waiting for device response](../images/decisions/DR-0042-silent-before.png)

After, when 10 s have passed:

![Status Upload Failed. The log says: The coaster did not answer. Turn it off, then turn it on again with the button held, and try again](../images/decisions/DR-0042-silent-after.png)

### Web page, with a file over 2 MB

Now, the file is sent, and the result is as in #46. After, at once:

![Status Upload Failed. The log says: The firmware file is too large. The coaster has room for 2 MB](../images/decisions/DR-0042-too-large-after.png)

### Command-line tool, when the coaster does not answer

Now, the tool waits for ever after this line:

```text
Initiating contact with device
```

After, when 10 s have passed, with exit code 1:

```text
Initiating contact with device
Error: Custom { kind: TimedOut, error: "The coaster did not answer. Turn it off, then turn it on again with the button held, and try again." }
```

### Command-line tool, with a file over 2 MB

Now, the file is sent, and the result is as in #46. After, at once, with exit code 1:

```text
Initiating contact with device
Error: Custom { kind: Other, error: "The firmware file is too large. The coaster has room for 2 MB." }
```

## Why this option

- Every user gets the size check and the advice as soon as they use the new tools, whatever bootloader they have.
- With a new bootloader, trying again just works. The coaster does not have to be turned off.
- A restart works wherever the first session stopped. A trial stopped it after every possible byte.
- After a file that is too large, the coaster is still ready for the right one.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | A wrong file can install damaged firmware. An interrupted update looks like a broken coaster |
| Change only the host tools | No new bootloader | Older tools could still send an image that is too large, and every interrupted update would need the power turned off |
| Change only the bootloader | No time limits to choose | Coasters in use would gain nothing |
| Let the bootloader give up after a time limit, instead of looking for `Hello` | Simpler to read messages | The next try works only after the limit has passed. A user who pauses a computer could lose the update |
| Use the existing reason `DownloadHashMismatch` for an image that is too large | No change of protocol | The tools would say that the image arrived damaged, which is wrong |
| Start the application after refusing an image as too large | Like a damaged image | The user must enter update mode again to send the right file |
| Let the tools carry on an interrupted update with an old bootloader | No need to turn the coaster off | Works only with exactly the same file, and relies on how old bootloaders treat a wrong chunk |
| Keep the limit of 120 s for a whole update in the web page | Also stops an endless exchange of damaged chunks | It stops updates that are going well, and hides a rejected image. The user can choose Disconnect |
| Make the incoming partition smaller | The flash code would refuse the image | The swap needs the extra block, and coasters in use have this layout |

## Consequences

- The protocol gains one value. The bytes of a normal update do not change, in either direction.
- Released tools with a new bootloader: normal updates work. If the coaster refuses an image, they stop with a less clear
  error. They cannot always start again after an interruption, because they do not skip old messages.
- New tools with a released bootloader: everything works as today, plus the size check and the time limit.
- The web page can install images that take longer than 120 s, and reports a rejected one.
- `Hello` must keep its six bytes, or a coaster will not recognise it part-way through an update.
- If the application's flash ever grows, the 2 MB in the host tools must grow too.
- The new bootloader reaches only new coasters, or those updated with a debug probe.
- The bootloader's version number does not change here. OI-0016 is about that.
- OI-0015 is closed. Writing the "update requested" value over SWD worked in the measurement above.
- Stored data and dependencies do not change.

## Benefits

- Firmware with its end cut off cannot be installed.
- No update waits for ever without an explanation.
- The mark for the known bug #46 goes, so the test protects the fix from now on.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A slow coaster is taken for a silent one | Very unlikely, minor. The old firmware is kept | The limits are 5 and 40 times as long as what was measured |
| The download loop is changed a lot, and the bootloader cannot be updated over USB | Unlikely, serious | The transfer tests run every path. A real coaster is updated with the new bootloader before this is merged |
| If a tool is stopped just after the last chunk, the coaster has already accepted the image. The next session then ends with an error, although the new firmware is installed | Unlikely, minor. The same as today | None. The coaster starts the new firmware |

## Verification

Tests are written first, and seen to fail.

**Existing tests that change.** Approving this record approves these changes:

| Test | Now | After |
|---|---|---|
| `an_image_too_large_for_the_application_is_not_installed` | Expected failure for #46 | The mark goes. The coaster refuses the image before it asks for a chunk |
| `an_image_too_large_for_the_flash_is_not_installed` | Expects the coaster to reset part-way | Expects the same refusal |
| `damaged_messages_are_errors`, `unexpected_messages_are_errors` | Expect an error at once, in every state | Before the answer to `Hello`, such messages are skipped, because they can be left over from an earlier session. The other states do not change |

**New tests:**

| Test | Requirement |
|---|---|
| **XFR:** a first session is stopped after each possible number of bytes. The next one first receives what the coaster had still to send, from each possible byte. It then installs its own image | BOOT-12 |
| **XFR:** after a refusal, the right image can be sent at once. The screen shows "Waiting" when an update starts again | BOOT-10, BOOT-12 |
| **UT-HOST:** 2 MB is accepted, and one byte more is refused before anything is sent. Old messages before the answer to `Hello` are skipped. The time limits are right in each state | HOST-06, HOST-07 |
| **CLI and WEB:** a file that is too large, and a coaster that does not answer, give the messages above | HOST-06, HOST-07 |
| **WEB:** an upload that takes longer than 120 s completes | HOST-03 |
| **WEB:** the page is reloaded during an upload, and the next upload works | BOOT-12 |

**On the test coaster,** before this is merged, with the new bootloader: stop a session part-way and start again,
announce an image that is too large, send an image with a wrong hash, and install the application. With the released
bootloader: the new command-line tool gives its message. Then the known-good firmware is put back.

**Not tested:** the web page with a real coaster, the command-line tool on Windows and macOS, and a real loss of power.

## Changes to grounding documents

Applied after approval. BOOT-11 is left free, because another proposal uses it.

````diff
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
@@ 9. Bootloader and firmware update @@
-| BOOT-10 | The bootloader shall reject an image that is too large before the transfer starts. | Planned | Review. Today the write fails part-way and the device resets. |
+| BOOT-10 | The bootloader shall reject an image that is too large before the transfer starts. | Implemented | `firmware_download.rs`. Bootloaders up to release v2026.1.0 do not. |
+| BOOT-12 | In update mode, the bootloader shall start a new transfer whenever a host tool starts a session, even if an earlier transfer was interrupted. | Implemented | `firmware_download.rs`. Bootloaders up to release v2026.1.0 must be turned off and on first. |
@@ 10. Host update tools @@
+| HOST-06 | The host tools shall refuse a firmware file that is too large for the device, before sending anything. | Implemented | `smartcoaster-host-core/src` |
+| HOST-07 | The host tools shall stop with a message that says what to do when the device does not answer. | Implemented | `smartcoaster-host-core/src`, `firmware-loader-cli/src`, `web-interface/index.html` |
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ 8.3 Update protocol, in the diagram @@
     H->>B: ReadyToDownload(size, image version, hash)
+    opt Image larger than the active partition
+        B->>H: Goodbye(ImageTooLarge), then wait for Hello
+    end
     B->>H: ReadyToDownloadResponse(chunk size = 256)
@@ 8.4 Message format @@
 - **Buffers:** 1024 bytes on the device and 4096 on the host.
+- **`Hello` is always the same six bytes.** They cannot appear inside another message from the host. The bootloader looks
+  for them at every byte, so it recognises a new session even if the last one stopped in the middle of a message.
@@ 8.5 Session states @@
-The host session also gives an error for an empty image, before it sends anything, for a chunk size of 0 or over 256, and
-for a chunk number past the end of the image. Its progress is the number of chunks sent, out of the image size divided by
-the chunk size, rounded up.
+The host session also gives an error for an empty image or one over 2 MB, before it sends anything, for a chunk size of 0
+or over 256, and for a chunk number past the end of the image. Its progress is the number of chunks sent, out of the image
+size divided by the chunk size, rounded up.
+
+What the coaster had still to send to an interrupted session arrives at the start of the next one. The host session skips
+everything before `HelloResp`, and a second `HelloResp`. It does not measure time, but tells the caller how long the
+coaster may be silent: 120 s after the last chunk, because a rejected image is erased first, and 10 s at any other time.
@@ 8.5 Session states, in the bootloader's diagram @@
         WaitingForChunk --> DownloadFinished: last chunk
+        WaitingForReadyToDownload --> WaitingForHello: image too large, send Goodbye
+        WaitingForReadyToDownload --> WaitingForReadyToDownload: Hello
+        WaitingForChunk --> WaitingForReadyToDownload: Hello
         DownloadFinished --> [*]: send Goodbye
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ 3.5, XFR @@
-link lost at each stage; new firmware
+link lost at each stage; host stopped at each byte, then a new session; new firmware
@@ 3.5, CLI @@
-unplugged part-way; no port found; options |
+unplugged part-way; coaster that does not answer; file too large; no port found; options |
@@ 3.5, WEB @@
-unplugged part-way; version display |
+unplugged part-way; reloaded part-way; coaster that does not answer; file too large; version display |
@@ 7.2 Release image and bootloader @@
-| RT-05 | Damaged image | A wrong hash is refused, the tool reports failure, and the old application still runs |
-| RT-06 | Interrupted transfer | Reset part-way through; the old application still runs and a second attempt succeeds |
+| RT-05 | Damaged or too large image | A wrong hash is refused, the tool reports failure, and the old application still runs. An image announced as one byte over 2 MB is refused before any chunk |
+| RT-06 | Interrupted transfer | Reset part-way through; the old application still runs and a second attempt succeeds. Stop the tool part-way through; a second attempt succeeds without a reset |
@@ 9. Requirement coverage @@
 | BOOT-07 | UT-MSG, UT-HOST, XFR, ST-2 | RT-04 |
+| BOOT-10 | XFR | RT-05 |
+| BOOT-12 | XFR, WEB | RT-06 |
@@ 9. Requirement coverage @@
 | HOST-05 | WEB | - |
+| HOST-06 | UT-HOST, CLI, WEB | - |
+| HOST-07 | UT-HOST, CLI, WEB | - |
--- a/docs/UI_SPECIFICATION.md
+++ b/docs/UI_SPECIFICATION.md
@@ 9.1 On the coaster @@
 - If the firmware fails its check, no message is shown and the existing firmware starts.
+- If the firmware is too large, or an update is started again part-way, step 3 is shown again.
@@ 9.2 Web page @@
-error to the log. An upload stops with an error after 120 s.
+error to the log.
@@ 9.2 Web page @@
 If the firmware file is empty, the upload fails with "The firmware file is empty." and nothing is sent to the coaster.
+If it is over 2 MB, the upload fails with "The firmware file is too large. The coaster has room for 2 MB.", also before
+anything is sent.
+
+If the coaster sends nothing for 10 s, or for 120 s after the last chunk, the upload fails with "The coaster did not
+answer. Turn it off, then turn it on again with the button held, and try again."
@@ 9.3 Command-line tool @@
 If the file is empty, it stops before it sends anything, with the message "The firmware file is empty." and exit code 1.
+
+If the file is over 2 MB, or the coaster does not answer, it stops with the same message as the web page, and exit code 1.
+The time limits are also the same.
````
