# DR-0034: Refuse impossible chunk sizes and empty images, and count the chunks sent

| | |
|---|---|
| **Status** | Approved, with a [follow-up](#follow-up-the-bar-after-a-successful-update) |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31. Follow-up: Paul Hampson, 2026-12-31 |
| **Requirements** | HOST-01 becomes Implemented |
| **Related** | Fixes [#30](https://github.com/paulhampson/smart-coaster-fw/issues/30), [#31](https://github.com/paulhampson/smart-coaster-fw/issues/31) and [#51](https://github.com/paulhampson/smart-coaster-fw/issues/51). Not fixed here: [#50](https://github.com/paulhampson/smart-coaster-fw/issues/50). Tests from [DR-0007](DR-0007-unit-tests-in-ci.md) and [DR-0013](DR-0013-host-tool-tests.md) |

## Context

The host session is the code that the command-line tool and the web page share. The coaster tells it how large each chunk
should be, then asks for the chunks by number, starting from 0. The session has these faults:

| Fault | Effect | Issue |
|---|---|---|
| The chunk size is not checked | A size of 0 always panics. A size over 256 panics if more than 256 bytes are left when a chunk is asked for | #30 |
| An empty image is not checked | Debug builds panic. Release builds have already told the coaster to expect 0 bytes. It then waits for a chunk that never comes, until it is turned off | #30 |
| The total is worked out from one byte less than the size | A 257-byte image is shown as 1 chunk, not 2 | #31 |
| Progress is the number of the last chunk asked for | It stops at 11/12 | #51 |

Trying out the fix showed two more faults, which belong to the same lines:

- **Very high chunk numbers in the web page.** The place of a chunk is its number times the chunk size. In the web page,
  numbers have 32 bits, so the result can wrap round. Asked for chunk 16,777,216 of 12, the page sends chunk 0 instead of
  giving an error, and would show "16777216/12 chunks".
- **The last step in the command-line tool.** The progress bar is drawn at most about 20 times a second, after a first
  burst. With a 118-chunk image and a fast simulated coaster, the last count drawn was between 80 and 93, even with the
  count itself put right. When the tool ends, the bar is removed.

Released bootloaders always ask for 256 bytes and for chunks that exist. Users can therefore see only the faults in the
progress today, and the empty image if they choose an empty file.

Six tests already show #30, #31 and #51, marked as expected failures.

## Decision

The session refuses what it cannot send, and progress is the number of chunks sent.

```mermaid
flowchart TD
    s["Start"] --> e{"Image empty?"}
    e -- yes --> ee["Error, before anything<br/>is sent to the coaster"]
    e -- no --> h["Hello, then ReadyToDownload"]
    h --> c{"Chunk size<br/>1 to 256?"}
    c -- no --> ce["Error"]
    c -- yes --> t["Total = image size / chunk size,<br/>rounded up"]
    t --> r{"Chunk number<br/>below the total?"}
    r -- no --> re["Error, as today"]
    r -- yes --> p["Send chunk n<br/>Progress = n + 1"]
    p --> r
```

| Part | Change |
|---|---|
| `smartcoaster-host-core` | Two new errors, `EmptyImage` and `UnsupportedChunkSize`, which holds the size. The total is rounded up. The chunk number is compared with the total before its place is worked out. Progress is the chunk number plus one |
| Web page module | Texts for the two errors |
| Command-line tool | Texts for the two errors. When progress reaches the total, the bar is finished, so that it is always drawn full and stays on the screen |
| `index.html` | No change |

Chunk sizes from 1 to 255 still work, as they do today. A chunk that is sent again does not change the progress.

## User interface

The coaster's screen and LEDs do not change. The "now" and "after" pictures and texts come from the real tools with a
simulated coaster. "After" uses a trial version of the change.

### Web page, after a complete 3,000-byte update

Now:

![The progress bar is not quite full, and says 11/12 chunks](../images/decisions/DR-0034-before.png)

After:

![The progress bar is full, and says 12/12 chunks](../images/decisions/DR-0034-after.png)

During an update, each count is one higher than now. The first is 1.

### Web page, with an empty file

Now:

![Upload Failed. The log says three times: Chunk request out of bounds](../images/decisions/DR-0034-empty-before.png)

After:

![Upload Failed. The log says twice: The firmware file is empty](../images/decisions/DR-0034-empty-after.png)

### Command-line tool, at the end of a 1,000-byte update

Now, just before the tool ends. The bar is then removed:

```text
⠙ [##############################>---------] 3/4 chunks (0s)
```

After. The bar stays on the screen, also if the coaster then rejects the image:

```text
  [########################################] 4/4 chunks (0s)
```

### Command-line tool, with an empty file

Now, in a release build. A debug build panics:

```text
[2026-12-31T01:26:22.124Z ERROR smartcoaster_host_core] Chunk request out of bounds: offset 0 >= file size 0
[2026-12-31T01:26:22.124Z ERROR firmware_loader_cli] Session handler error: ChunkRequestOutOfBounds
Error: Custom { kind: Other, error: "Session error: ChunkRequestOutOfBounds" }
```

After, with exit code 1:

```text
Error: Custom { kind: Other, error: "The firmware file is empty." }
```

### Both tools, if a coaster asks for an impossible chunk size

Now, the session panics, for a size over 256 once a chunk is asked for. After, for example:

```text
The coaster asked for chunks of 512 bytes. Only 1 to 256 bytes are supported.
```

The command-line tool puts it in the same `Error: Custom { … }` text as above. The web page shows it in red in the log,
after "Upload failed:", with the status "Upload Failed".

## Why this option

- Each value is checked once, where it arrives, in the code that both tools share.
- The coaster's own screen already counts in this way, so the coaster and the computer show the same numbers.
- An empty image is refused before the coaster hears of it, so the coaster is still ready for the right file.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | Every update looks unfinished. A faulty device can make the tools panic |
| Count a chunk only when the coaster asks for the next one, or accepts the image | Counts only what has certainly arrived. No test expectation changes | Differs from the coaster's screen. The last step appears only at the very end, and never if the image is rejected |
| Use 256 when the size is not possible | The update might still work | It guesses. A coaster that expects another size would get the wrong bytes |
| Allow chunks over 256 bytes | Ready for faster updates | The chunk message holds exactly 256 bytes. It would be a change of protocol that nothing needs |
| Check for an empty file in each tool | Could be found before the port is opened | The same check in two places, and the session would still panic without it |
| Leave the command-line bar as it is, and only correct the count | Smaller | With a real image, the last count would usually not be drawn |

## Consequences

- HOST-01 becomes Implemented.
- The command-line tool leaves one more line on the screen: the full bar.
- The command-line tool still does not say that the update worked. That is #50.
- The bytes sent in a normal update, the firmware, the bootloader and stored data do not change. There is no new
  dependency.

## Benefits

- Progress reaches the total, in both tools and for every image size.
- No message from a coaster can make the session panic, as far as the tests can find.
- The marks for the three known bugs go, so the tests protect the fixes from now on.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The last chunk is counted just before it is sent, so a coaster that is unplugged at that moment leaves a full bar | Unlikely, minor | Both tools still report the error |
| A later bootloader that asks for larger chunks is refused by older tools | Unlikely, minor. Today they would panic | The message says what is wrong |

## Verification

The marks for #30, #31 and #51 are removed and the tests below are changed or added first, and they are seen to fail. Then
the code is changed.

**One existing check changes.** `progress_follows_the_requested_chunks` expects the counts 0, 1, 2, 3 for a 4-chunk image,
which is fault #51. It will expect 1, 2, 3, 4. Approving this record approves that change.

| Test | Requirement |
|---|---|
| **UT-HOST:** chunk sizes of 0, 257 and the highest possible number give `UnsupportedChunkSize`. Sizes of 1 and 256 work | HOST-01 |
| **UT-HOST:** an empty image gives `EmptyImage`, before anything is sent | HOST-01 |
| **UT-HOST:** the total is right for 1, 257 and 513 bytes, and for any image size and chunk size (property test) | HOST-01 |
| **UT-HOST:** progress counts the chunks sent, and does not change when a chunk is sent again | HOST-01 |
| **UT-HOST and XFR:** the two property tests with damaged messages now also damage what the coaster sends. They left this out because of #30 | BOOT-04, BOOT-05 |
| **CLI:** the last count shown is the total, for a small image and for one with over 100 chunks | HOST-01 |
| **CLI:** an empty file, and an impossible chunk size, give the message and exit code 1. For an empty file, the coaster gets nothing | HOST-01 |
| **WEB:** the last count shown is the total | HOST-03 |
| **WEB:** an empty file, an impossible chunk size and a very high chunk number give their messages and "Upload Failed" | HOST-03 |

**Not tested:** a real coaster, because update mode needs the button to be held while the power is turned on, and the test
bench cannot do that yet. Windows and macOS, where CI only builds the tool.

## Changes to grounding documents

The verification plan does not change. Applied after approval.

````diff
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
-| HOST-01 | A command-line tool for Linux, Windows and macOS shall send a firmware file to the device and show progress. | Partial | The progress shown stops one chunk short of the total. See [#51](https://github.com/paulhampson/smart-coaster-fw/issues/51). |
+| HOST-01 | A command-line tool for Linux, Windows and macOS shall send a firmware file to the device and show progress. | Implemented | `firmware-loader-cli/src`, `smartcoaster-host-core/src` |
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ 8.5 Session states @@
 Any other `Goodbye` means that the bootloader rejected the image. The host session then gives an error, as it does for an
 unexpected message, and both tools report that the update failed.
+
+The host session also gives an error for an empty image, before it sends anything, for a chunk size of 0 or over 256, and
+for a chunk number past the end of the image. Its progress is the number of chunks sent, out of the image size divided by
+the chunk size, rounded up.
--- a/docs/UI_SPECIFICATION.md
+++ b/docs/UI_SPECIFICATION.md
@@ 9.2 Web page @@
 Debug messages are grey, and hidden unless **Show debug messages** is ticked. There are several for each chunk.
 
+The chunk count is the number of chunks sent, out of the total. It starts at 1 and reaches the total with the last chunk.
+If the firmware file is empty, the upload fails with "The firmware file is empty." and nothing is sent to the coaster.
+
 ### 9.3 Command-line tool
@@ 9.3 Command-line tool @@
-It shows a progress bar with the chunk count and time left.
+It shows a progress bar with the time left and the chunk count, which works as on the web page. The full bar stays on the
+screen after the last chunk.
 
 If the firmware file is left out, it stops before it opens a port, with the message "No firmware file path provided" and
 exit code 1.
+
+If the file is empty, it stops before it sends anything, with the message "The firmware file is empty." and exit code 1.
````

## Follow-up: the bar after a successful update

*Added on 2026-12-31, and approved by Paul Hampson on the same day.*

[DR-0035](DR-0035-say-when-an-update-has-completed.md) was approved and merged while this change was in review. It removes the progress bar when the coaster has accepted the image, and then prints a message. This record says
that the full bar stays on the screen. Both cannot hold.

**Decision:** DR-0035 holds after a successful update. The full bar is still always drawn when the last chunk is sent, and
stays while the coaster checks the image. It is then removed, and the message takes its place. The full bar stays on the
screen only if the update fails after the last chunk, such as when the coaster rejects the image.

At the end of a successful 1,000-byte update, as DR-0035 shows it:

```text
Initiating contact with device
Firmware transfer completed - please wait for device to load firmware and boot
```

If the coaster rejects the image, as this record already shows it:

```text
Initiating contact with device
  [########################################] 4/4 chunks (0s)
Error: Custom { kind: Other, error: "The coaster rejected the firmware because it arrived damaged. It keeps its old firmware." }
```

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Keep the full bar above the message | The user can still see how much was sent. DR-0035 left this open until #51 was fixed | It undoes part of DR-0035, and its test that the bar is removed must change |

In a trial, the tests of both records passed together without changes. No code changes beyond joining the two changes. In
the UI specification, this replaces the sentence "The full bar stays on the screen after the last chunk." above:

````diff
--- a/docs/UI_SPECIFICATION.md
+++ b/docs/UI_SPECIFICATION.md
@@ 9.3 Command-line tool @@
-It shows a progress bar with the chunk count and time left.
+It shows a progress bar with the time left and the chunk count, which works as on the web page. If the update fails after
+the last chunk, the full bar stays on the screen.
 
 When the coaster has accepted the image, the bar is removed and the tool says "Firmware transfer completed - please wait
 for device to load firmware and boot", with exit code 0.
````
