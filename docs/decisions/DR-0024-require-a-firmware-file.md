# DR-0024: Require a firmware file in the command-line tool

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-30 |
| **Approved by** | *Name and date, once approved* |
| **Requirements** | HOST-01 stays Partial, with a different reason |
| **Related** | Fixes [#24](https://github.com/paulhampson/smart-coaster-fw/issues/24). Not fixed here: [#51](https://github.com/paulhampson/smart-coaster-fw/issues/51). Test from [DR-0013](DR-0013-host-tool-tests.md) |

## Context

The command-line tool takes the last argument that does not start with `--` as the firmware file. It also looks at the
path of its own program, and at the values of `--port` and `--log-level`. When the user leaves out the firmware file, it
therefore takes one of those instead:

| Command | What the tool takes as the firmware |
|---|---|
| `firmware-loader-cli` | Its own program file, which it starts to send |
| `firmware-loader-cli --port /dev/ttyACM0` | The serial port. It waits for data from it, and never ends |
| `firmware-loader-cli --log-level info` | A file called `info` |

All three were seen by running the tool on Linux, without a coaster. The tool's own file is about 16 MB, and the coaster
has 2 MB for new firmware, so from reading the code the update would fail part-way.

The tool already has an error for a missing file, but the program path is always there, so the error is never shown.

One test already shows the fault, marked as an expected failure.

## Decision

The tool leaves out its own program path, and any argument that directly follows `--port` or `--log-level`. Of the
arguments that are left, it takes the last one that does not start with `--`, as it does today. If there is none, it stops
with the error that it already has, and exit code 1.

```mermaid
flowchart LR
    a["Arguments"] --> b["Leave out the program path"]
    b --> c["Leave out options<br/>and their values"]
    c --> d{"Any left?"}
    d -- yes --> e["The last one is<br/>the firmware file"]
    d -- no --> f["Error, exit code 1"]
```

This happens before the tool lists or opens a port, so nothing is sent to a coaster.

Only `extract_firmware_file_path` in `firmware-loader-cli/src/util.rs` changes. Commands in the documented form work as they
do today, whether the options come before or after it.

## User interface

Only the output of the command-line tool changes, and only when the firmware file is left out.

**Now,** for `firmware-loader-cli`. It then sends its own program file:

```text
Starting SmartCoaster Firmware Loader
Available serial ports:
  - /dev/ttyS0
Connected to serial port
Loading firmware data from file
Initiating contact with device
```

**Now,** for `firmware-loader-cli --port /dev/ttyACM0`. It then waits for ever:

```text
Starting SmartCoaster Firmware Loader
Available serial ports:
  - /dev/ttyACM0
Connected to serial port
Loading firmware data from file
```

**Now,** for `firmware-loader-cli --log-level info`, with exit code 1:

```text
Starting SmartCoaster Firmware Loader
Available serial ports:
  - /dev/ttyS0
Connected to serial port
Loading firmware data from file
Error: Custom { kind: Other, error: "Failed to read firmware file: No such file or directory (os error 2)" }
```

**After,** for all three, with exit code 1:

```text
Starting SmartCoaster Firmware Loader
Error: Custom { kind: InvalidInput, error: "No firmware file path provided" }
```

The text around the message is how the tool already shows every error.

## Why this option

- It is the smallest change that fixes every case in the issue.
- Commands that name a firmware file in the documented way work as they do today.
- An option's value is found in the same way as `--port` already finds it, so the two cannot disagree.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | The tool can send a file that is not firmware, or wait for ever |
| Leave out only the program path | Even smaller | The value of `--port` or `--log-level` is still taken as the file |
| Use a library to read the arguments, such as `clap` | Help text, and errors for misspelt options | A new dependency and a review, for two options. It may refuse commands that work today |
| Also refuse unknown options and extra files | Catches typing mistakes | A change in behaviour that nobody has asked for. It could break existing scripts |
| Also check that the file is coaster firmware | Catches any wrong file | Needs a way to recognise firmware, which is a separate decision |

## Consequences

- Scripts that leave out the firmware file now get exit code 1 at once.
- A misspelt option is still ignored. Its value is still taken as the file if no file comes after it.
- HOST-01 stays Partial, because progress stops one chunk short of the total. That is #51.
- The firmware, the update protocol, the web page and stored data do not change. There is no new dependency.

## Benefits

- The tool can no longer send its own program to a coaster.
- The user is told what is missing.
- The mark for the known bug goes, so the test protects the fix from now on.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A command that works today is read differently | Unlikely, minor. Only `--log-level firmware.bin`, with the level itself missing, works today by accident. It will give an error | A unit test covers it |

## Verification

The mark for #24 is removed and the new tests are added first, and they are seen to fail. Then the code is changed.

| Test | Requirement |
|---|---|
| **CLI:** `needs_a_firmware_file` runs the tool with no arguments, with only `--port`, with only `--log-level`, and with both. Each time it checks for the message, exit code 1, and that no port was opened | HOST-01 |
| **Unit test in the tool:** the file is found with the options before it, after it, on both sides, or left out | HOST-01 |
| **Unit test in the tool:** no file is found when there is only the program path, or only options, with or without their values | HOST-01 |

**Not tested:** Windows and macOS, where CI only builds the tool, and a real coaster. The tool now stops before it uses a
port, so a coaster would show nothing more.

## Changes to grounding documents

The architecture and the verification plan do not change. Applied after approval.

````diff
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
-| HOST-01 | A command-line tool for Linux, Windows and macOS shall send a firmware file to the device and show progress. | Partial | Works when a file is given. If the file path is left out, the tool uses its own program file as the firmware. |
+| HOST-01 | A command-line tool for Linux, Windows and macOS shall send a firmware file to the device and show progress. | Partial | The progress shown stops one chunk short of the total. See [#51](https://github.com/paulhampson/smart-coaster-fw/issues/51). |
--- a/docs/UI_SPECIFICATION.md
+++ b/docs/UI_SPECIFICATION.md
@@ 9.3 Command-line tool @@
 It shows a progress bar with the chunk count and time left.
+
+If the firmware file is left out, it stops before it opens a port, with the message "No firmware file path provided" and
+exit code 1.
````
