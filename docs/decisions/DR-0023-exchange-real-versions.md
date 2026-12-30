# DR-0023: Exchange the versions of the bootloader and the host tool

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-30 |
| **Approved by** | |
| **Requirements** | BOOT-07 changes from Partial to Implemented |
| **Related** | Fixes [#26](https://github.com/paulhampson/smart-coaster-fw/issues/26). [OI-0011](../OPEN_ITEMS.md) |

## Context

BOOT-07 says that the bootloader and host shall exchange their real version numbers. Two messages have a field for this,
but both always hold 0.0.0:

- `HelloResp`, from the bootloader
- `ReadyToDownload`, from the host

What limits the choice:

- The requirement does not say what the host's version is: that of the tool, or that of the firmware image it sends.
- A `.bin` file has no version that a tool can find. Only the web page's "Load Latest Release" knows a release name.
- That name is not the application's own version. Release v2026.1.0 contains application 0.3.1.
- Coasters in use keep their old bootloader. All released bootloaders send 0.0.0 and ignore the version that they receive.
- The field holds three whole numbers, each up to 65535.

## Decision

Each side sends **the version of its own program**. For the host, that is the version of the tool, not of the image.

```mermaid
sequenceDiagram
    participant H as Host tool
    participant B as Bootloader
    H->>B: Hello
    B->>H: HelloResp(mode, version of the bootloader)
    H->>B: ReadyToDownload(size, version of the host tool, hash)
```

| Sender | Version sent | Today that would be |
|---|---|---|
| Bootloader | The version in its `Cargo.toml` | 0.4.0 |
| Command-line tool | The version in its `Cargo.toml` | 0.3.1 |
| Web page | The version in its footer, such as `v2026.1.1` | 2026.1.1 |
| Web page that is not a release, such as `dev` | 0.0.0, which means "not known" | 0.0.0 |

| Part | Change |
|---|---|
| `smartcoaster-messages` | A function that reads a `VersionNumber` from text such as `0.4.0` or `v2026.1.1`. Anything after the three numbers, such as `-rc1`, is left out |
| `smartcoaster-bootloader-core` | The download loop is given the version to send |
| `smartcoaster-bootloader` | Passes its own version. It is worked out when the bootloader is built, so a version that cannot be read stops the build |
| `smartcoaster-host-core` | The session is given the version to send. So is the web page module |
| Command-line tool | Passes its own version |
| `index.html` | Passes the version that CI already puts in the page |

Neither side acts on the version it receives. The host accepts every version, including 0.0.0.

## User interface

No change to the coaster's screen, its LEDs, the web page or the normal output of the command-line tool.

Only the numbers in the most detailed log change. The command-line tool shows it with `--log-level trace`, and the web page
writes it to the browser's console. These two lines are from the real tool and a simulated coaster, with the time and hash
left out.

Now:

```text
TRACE smartcoaster_host_core] Received hello response: HelloResp { mode: Bootloader, version: VersionNumber { major: 0, minor: 0, patch: 0 } }
TRACE smartcoaster_host_core] ReadyToDownload message: ReadyToDownload(ReadyToDownload { image_size_bytes: 300, version: VersionNumber { major: 0, minor: 0, patch: 0 }, hash: ... })
```

After:

```text
TRACE smartcoaster_host_core] Received hello response: HelloResp { mode: Bootloader, version: VersionNumber { major: 0, minor: 4, patch: 0 } }
TRACE smartcoaster_host_core] ReadyToDownload message: ReadyToDownload(ReadyToDownload { image_size_bytes: 300, version: VersionNumber { major: 0, minor: 3, patch: 1 }, hash: ... })
```

With an old bootloader, the first line stays as it is now.

## Why this option

- It is what BOOT-07 says: the versions of the two programs that are talking.
- The tool always knows its own version. It cannot always know the image's.
- Each side can later adapt to what the other side supports, which needs the versions of the programs.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | BOOT-07 is not met, and new bootloaders keep giving no way to tell them apart |
| Send the version of the firmware image | The bootloader could show it, or refuse an older image | A local `.bin` file has no version to find, so it would often be 0.0.0. It would first need a version stored in the image at a fixed place, and older images would still have none |
| Send the version of `smartcoaster-host-core` from both tools | Less code, as the tools pass nothing | Users never see that number, so it does not say which tool they have. The two tools could not be told apart |
| Send the image's version as well, in a new field | Gives both | Nothing uses it yet, and it has the problem above. It can be added later |
| Show the bootloader's version to the user | Useful when asking for support | It is a new feature, with its own design. This change makes it possible |

## Consequences

- From this change on, 0.0.0 means an older program, or a web page that is not a release.
- The versions must be raised when the programs change, or they say little. The bootloader's code has changed since release
  v2026.1.0, but its version is still 0.4.0. This change leaves the versions alone, as they are set for a release.
- `HelloResp` and `ReadyToDownload` can be up to 6 bytes longer, because CBOR uses more bytes for larger numbers. The format
  does not change, and both messages still fit the buffers of released bootloaders.
- Stored data does not change. There is no new dependency.

## Benefits

- A log of an update shows which bootloader and tool took part.
- Later versions of either program can tell what the other one supports.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A released bootloader refuses a version that is not 0.0.0 | Very unlikely, serious | Its source, checked at v0.3.0 and v2026.1.0, reads the same three numbers and does not use them |
| Host tools stop working with a bootloader that sends 0.0.0 | Very unlikely, serious | A test runs a whole update with 0.0.0 |
| The new bootloader does not work on a coaster | Unlikely, serious | It cannot be tested here through a whole update. OI-0011 already requires that before a bootloader is released |

## Verification

These tests are written first, and seen to fail.

| Test | Requirement |
|---|---|
| **UT-MSG:** a version is read from text, with and without `v` and a suffix. Text that is not a version, or has a number that is too large, gives nothing | BOOT-07 |
| **UT-HOST:** the session sends the version it was given, and accepts a bootloader that sends 0.0.0 or any other version | BOOT-07 |
| **XFR:** in a whole transfer, each side sends its own version. A transfer also works with a coaster that sends 0.0.0 | BOOT-07 |
| **CLI:** the tool sends the version in its `Cargo.toml` | BOOT-07 |
| **WEB:** the page sends its release version, and 0.0.0 when it is not a release | BOOT-07 |

**Not tested automatically:** that the real bootloader passes its own version, because it builds only for the RP2040. The
build checks that the version can be read. RT-04 covers the rest when the on-target tests exist.

## Changes to grounding documents

The UI specification does not change. Applied after approval.

````diff
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
-| BOOT-07 | The bootloader and host shall exchange their real version numbers. | Partial | The fields exist but are always 0.0.0. |
+| BOOT-07 | The bootloader and host shall exchange their real version numbers. | Implemented | Each sends the version of its own program. Bootloaders up to release v2026.1.0 send 0.0.0. |
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ 8.3 Update protocol @@
-    B->>H: HelloResp(mode, version)
+    B->>H: HelloResp(mode, bootloader version)
     H->>H: Calculate Ascon-Hash256 of the image
-    H->>B: ReadyToDownload(size, version, hash)
+    H->>B: ReadyToDownload(size, host tool version, hash)
@@ 8.4 Message format @@
-| `HelloResp` | Device to host | General 1 | Mode, version | 13 |
+| `HelloResp` | Device to host | General 1 | Mode, version | 13 to 19 |
@@
+- **Versions are those of the two programs,** not of the firmware image. 0.0.0 means "not known": bootloaders up to
+  release v2026.1.0 send it, and so does a web page that is not a release. Neither side acts on the version it receives.
 - **Buffers:** 1024 bytes on the device and 4096 on the host.
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
-| BOOT-07 | UT-MSG, XFR | RT-04 |
+| BOOT-07 | UT-MSG, UT-HOST, XFR, CLI, WEB | RT-04 |
````
