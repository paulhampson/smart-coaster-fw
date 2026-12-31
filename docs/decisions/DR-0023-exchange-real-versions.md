# DR-0023: Exchange the versions of the bootloader and the firmware image

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Requirements** | BOOT-07: clearer text, and from Partial to Implemented |
| **Related** | Fixes [#26](https://github.com/paulhampson/smart-coaster-fw/issues/26). [OI-0011](../OPEN_ITEMS.md), [OI-0016](../OPEN_ITEMS.md) |

## Context

BOOT-07 says that the bootloader and host shall exchange their real version numbers. Two messages have a field for this,
but both always hold 0.0.0:

- `HelloResp`, from the bootloader
- `ReadyToDownload`, from the host

The requirement does not say which version the host sends. Paul Hampson chose the version of the firmware image on
2026-12-30, rather than the version of the tool that sends it.

What limits the design:

- A `.bin` file holds no version that a tool can find, so one must be put there first.
- Released images will never have one.
- Coasters in use keep their old bootloader. All released bootloaders send 0.0.0 and ignore the version that they receive.
- The field holds three whole numbers, each up to 65535.

## Decision

The application image carries its version at a fixed place. The host session reads it from there and sends it. The
bootloader sends its own version.

```mermaid
flowchart LR
    c["Version in the<br/>application's Cargo.toml"] -- build --> i["Block in the .bin file"]
    i --> h["Host session reads it"] -- ReadyToDownload --> b["Bootloader"]
    v["Version in the<br/>bootloader's Cargo.toml"] -- build --> b
    b -- HelloResp --> h
```

### The version block

The block is 24 bytes, directly after the interrupt vector table, which is 192 bytes long on the RP2040.

| Bytes in the `.bin` file | Holds |
|---|---|
| 0 to 191 | Vector table, as today |
| 192 to 207 | The text `SmartCoaster ver`, which shows that a version follows |
| 208 to 213 | Major, minor and patch, two bytes each, lowest byte first |
| 214 to 215 | Zero, kept for later use |
| 216 onwards | The program, as today |

If the text is not there, or the file is too short, the host sends 0.0.0, which means "not known". The update goes on.

### Which number

The version is the one in the application's `Cargo.toml`, which the About screen shows. Today that is 0.3.1. For the
bootloader it is 0.4.0. Anything after the three numbers, such as `-rc1`, is left out.

### What changes

| Part | Change |
|---|---|
| `smartcoaster-messages` | Reads a `VersionNumber` from text such as `0.3.1`. Defines the version block, and finds it in an image. The application and the host tools share this code, so they cannot disagree |
| `smartcoaster-application` | Holds the block. `memory.x` puts it after the vector table |
| `smartcoaster-host-core` | Sends the version found in the image |
| `smartcoaster-bootloader-core` | The download loop is given the version to send |
| `smartcoaster-bootloader` | Passes its own version |
| `cargo xtask build application` | Fails if the finished `.bin` file does not hold the application's version. CI already runs this command |
| Command-line tool, web page | No change. Both use the host session |

Both versions are worked out when the firmware is built, so one that cannot be read stops the build. Neither side acts on
the version it receives. The host accepts every version, including 0.0.0.

## User interface

No change to the coaster's screen, its LEDs, the web page or the normal output of the command-line tool.

Only the numbers in the most detailed log change. The command-line tool shows it with `--log-level trace`, and the web page
writes it to the browser's console. The first pair of lines is from the real tool and a simulated coaster. The time and
hash are left out.

Now:

```text
TRACE smartcoaster_host_core] Received hello response: HelloResp { mode: Bootloader, version: VersionNumber { major: 0, minor: 0, patch: 0 } }
TRACE smartcoaster_host_core] ReadyToDownload message: ReadyToDownload(ReadyToDownload { image_size_bytes: 300, version: VersionNumber { major: 0, minor: 0, patch: 0 }, hash: ... })
```

After, with a new bootloader and a new image:

```text
TRACE smartcoaster_host_core] Received hello response: HelloResp { mode: Bootloader, version: VersionNumber { major: 0, minor: 4, patch: 0 } }
TRACE smartcoaster_host_core] ReadyToDownload message: ReadyToDownload(ReadyToDownload { image_size_bytes: 211872, version: VersionNumber { major: 0, minor: 3, patch: 1 }, hash: ... })
```

With an old bootloader the first line stays as it is now. With an old image the second one does.

## Why this option

- The version comes from the image itself, so it is right for the latest release and for a local file.
- A fixed place is quick to read, and the text in front of it makes a wrong reading very unlikely.
- The build checks the real `.bin` file, so a later change to the linker file cannot lose the version unnoticed.

It has been tried in a build that was not kept. The block was at the place given above, the application grew by 24 bytes
of flash, and static RAM did not change. Releases v0.3.0 and v2026.1.0 do not contain the text.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | BOOT-07 is not met |
| Send the version of the host tool | Always known. No change to the image | Paul Hampson chose the image's version |
| Search the whole image for the text | No change to `memory.x` | Another copy of the text in the image could be found by mistake. A fixed place is simpler to describe and check |
| Add the version to the end of the `.bin` file, in `xtask` | No change to the application or `memory.x` | A build made in another way would have no version, and neither would firmware read back from a coaster at a known place |
| Use the Raspberry Pi "binary info" format | A standard. `picotool` can read it | It holds addresses of text elsewhere in flash, so a tool must follow them. It needs a new dependency, or more code of our own |
| Let the web page send the name of the latest release, such as v2026.1.0 | Works for released images today | Works only for that button. The name is not the application's version, so the same file would have two versions |
| Send the release tag instead of the `Cargo.toml` version | Users know this name | A build without a tag has none, and a build after a tag has text that does not fit three numbers |
| Let the bootloader show the version, or refuse an older image | Useful to users | New features, with their own design. This change makes them possible |

## Consequences

- The host sends 0.0.0 for every image released so far, and for any file that is not a coaster application.
- The place and layout of the block become fixed. Tools in use will look for it there in all later images.
- The program starts 24 bytes later in flash. Its vector table, and so the way the bootloader starts it, does not move.
- The versions must be raised when the programs change, or they say little. Neither has been raised since release
  v2026.1.0, although the code has changed. OI-0016 records this.
- `HelloResp` and `ReadyToDownload` can be up to 6 bytes longer, because CBOR uses more bytes for larger numbers. The format
  does not change, and both messages still fit the buffers of released bootloaders.
- Stored data does not change. There is no new dependency from outside this repository. The application and `xtask` now
  use `smartcoaster-messages`.

## Benefits

- A log of an update shows which bootloader took part and which firmware was sent.
- A later bootloader can show or check the version of what it is about to install.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The change to `memory.x` stops the application from starting | Unlikely, serious | The smoke job on the bench runs firmware built from this change on a real coaster |
| A released bootloader refuses a version that is not 0.0.0 | Very unlikely, serious | Its source, checked at v0.3.0 and v2026.1.0, reads the same three numbers and does not use them |
| Host tools stop working with a bootloader that sends 0.0.0 | Very unlikely, serious | A test runs a whole update with 0.0.0 |
| The new bootloader does not work on a coaster | Unlikely, serious | A whole update over USB cannot be tested on the bench yet. OI-0011 already requires that before a bootloader is released |

## Verification

These tests are written first, and seen to fail.

| Test | Requirement |
|---|---|
| **UT-MSG:** a version is read from text, with and without a suffix. Text that is not a version, or has a number that is too large, gives nothing | BOOT-07 |
| **UT-MSG:** the block has exactly the bytes above. It is found in an image, and not in one that is too short, has other text or has the block elsewhere | BOOT-07 |
| **UT-HOST:** the session sends the version in the image, and 0.0.0 if there is none. It accepts a bootloader that sends 0.0.0 or any other version | BOOT-07 |
| **XFR:** in a whole transfer, the coaster sends its version and the host sends the image's. A transfer also works with a coaster that sends 0.0.0 and an image without a version | BOOT-07 |
| **ST-2:** the build fails if the real `.bin` file does not hold the application's version. Unit tests in `xtask` cover the check | BOOT-07 |

**On a coaster:** the bench's smoke job, with the final build.

**Not tested:** that the real bootloader passes its own version, because it builds only for the RP2040. The build checks
that the version can be read. RT-04 covers the rest when the on-target tests exist.

## Changes to grounding documents

The UI specification does not change. Applied after approval.

````diff
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
-| BOOT-07 | The bootloader and host shall exchange their real version numbers. | Partial | The fields exist but are always 0.0.0. |
+| BOOT-07 | The bootloader and host shall exchange real version numbers: the bootloader its own, and the host that of the firmware image. | Implemented | Bootloaders and images up to release v2026.1.0 give 0.0.0, which means "not known". |
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ 8.3 Update protocol @@
-    B->>H: HelloResp(mode, version)
-    H->>H: Calculate Ascon-Hash256 of the image
-    H->>B: ReadyToDownload(size, version, hash)
+    B->>H: HelloResp(mode, bootloader version)
+    H->>H: Calculate Ascon-Hash256 of the image, and read its version
+    H->>B: ReadyToDownload(size, image version, hash)
@@ 8.4 Message format @@
-| `HelloResp` | Device to host | General 1 | Mode, version | 13 |
+| `HelloResp` | Device to host | General 1 | Mode, version | 13 to 19 |
@@
+- **Versions:** 0.0.0 means "not known". Bootloaders up to release v2026.1.0 send it, and the host sends it for an image
+  that does not hold its version. Neither side acts on the version it receives.
 - **Buffers:** 1024 bytes on the device and 4096 on the host.
+
+The host finds the image's version in a block of 24 bytes that `memory.x` puts directly after the vector table, 192 bytes
+from the start of the image. It holds the text `SmartCoaster ver`, then major, minor and patch as two bytes each, lowest
+byte first, then two zero bytes. Its place and layout must not change, because tools in use look for it there.
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ 3.1 @@
-| ST-2 | Build bootloader, application (release and `test-cli`), command-line tool on three systems, and WASM | A build fails |
+| ST-2 | Build bootloader, application (release and `test-cli`), command-line tool on three systems, and WASM | A build fails, or the application's `.bin` file does not hold its version |
@@ 9 @@
-| BOOT-07 | UT-MSG, XFR | RT-04 |
+| BOOT-07 | UT-MSG, UT-HOST, XFR, ST-2 | RT-04 |
````
