# DR-0013: Test the command-line tool and web page against a simulated coaster

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Requirements** | None changed. Tests cover HOST-01 to HOST-05 |
| **Related** | Verification plan, tests CLI and WEB. Dependency review of [playwright-core](../dependency-review/playwright-core.md). Follows [DR-0011](DR-0011-testable-download-loop.md). Bugs [#10](https://github.com/paulhampson/smart-coaster-fw/issues/10), [#24](https://github.com/paulhampson/smart-coaster-fw/issues/24), [#31](https://github.com/paulhampson/smart-coaster-fw/issues/31), [#50](https://github.com/paulhampson/smart-coaster-fw/issues/50), [#51](https://github.com/paulhampson/smart-coaster-fw/issues/51) and [#52](https://github.com/paulhampson/smart-coaster-fw/issues/52) |

## Context

People update a coaster with the command-line tool or the web page. CI builds both, but never runs them. The session logic
they share is tested; the serial port, options, progress, messages and page around it are not. The verification plan asks
for both to be run against a simulated bootloader (CLI and WEB, section 3.5).

A trial of this change ran both tools through whole transfers. It found:

| Found in the trial | What this change does |
|---|---|
| If the computer lists no serial ports, the command-line tool ignores `--port`, sends nothing, and exits as if it had succeeded | Fixes it. A pseudo-terminal is never listed, so the tests depend on `--port` working |
| The command-line tool never prints its "transfer completed" message | Not fixed. [#50](https://github.com/paulhampson/smart-coaster-fw/issues/50) |
| Progress stops one chunk short of the total in both tools, such as 11/12, even after a complete transfer | Not fixed. [#51](https://github.com/paulhampson/smart-coaster-fw/issues/51) |
| If the coaster is unplugged during an update, the web page cannot connect again until it is reloaded | Not fixed. [#52](https://github.com/paulhampson/smart-coaster-fw/issues/52) |
| A web page module built with an old `wasm-opt` does not start. The published page is not affected | Adds a note to AGENTS.md. The new tests would catch it |

What limits the choice: no coaster is available, and the simulated bootloader must use the real download loop, so that it
cannot drift from what coasters do.

## Decision

Add a simulated coaster in update mode, and run the real command-line tool and the built web page against it in two new
CI jobs, `system` and `web`.

```mermaid
flowchart LR
    subgraph sim["smartcoaster-bootloader-sim"]
        loop["Real download loop,<br/>updater and start-up swap"]
        flash["Flash in memory"]
        loop --- flash
    end
    cli["Real firmware-loader-cli"] -- "pseudo-terminal" --- loop
    subgraph chrome["Headless Chromium"]
        page["Built web page<br/>and WASM module"] --- fake["Fake Web Serial port"]
    end
    fake -- "Playwright, then a pipe" --- loop
```

**1. `smartcoaster-bootloader-sim`,** a new crate used only by tests.

- The flash model and `Coaster` type move here from the XFR tests, which then use them from here. The XFR tests
  themselves do not change.
- It runs the download loop on any blocking connection, and can change the image hash on the way in, so that the real
  loop rejects the image.
- Its program does this on standard input and output, for the web page tests. Afterwards it writes the firmware that the
  coaster would start to a file.

**2. CLI tests** are in `firmware-loader-cli/tests`. They start the real program. The pseudo-terminal comes from the
`serialport` crate, which the tool already uses. They run on Linux only.

**3. WEB tests** are in `web-interface-tests`, in JavaScript, with Node's built-in test runner and `playwright-core`. A
small local server gives the page a made-up "latest release", so that the tests do not depend on what has been released.

**4. One change to the command-line tool.**

| Case | Today | Becomes |
|---|---|---|
| `--port` given, no ports listed | "No serial ports found!", exit code 0 | Uses the given port |
| No `--port`, no ports listed | "No serial ports found!", exit code 0 | Same message, exit code 1 |
| Any port listed | Uses `--port`, or else the first port | No change |

**5. CI**

| Job | Does |
|---|---|
| `system` | Runs the CLI tests |
| `web` | Takes the page that `build-wasm` built, installs the browser, runs the WEB tests |

As the verification plan says, a firmware release now waits for both jobs, and a web page release waits for `web`.

## Why this option

- Everything that decides whether an update works is the real code. Only the flash, the cable and the browser's serial
  port are stand-ins.
- The web tests use the very files that would be published.
- No new Rust dependency, and one JavaScript package with no dependencies of its own.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | Faults in either tool are found by users, during an update |
| A scripted bootloader that replays fixed replies | Less code | It would not check that the image arrives and starts, and could drift from the real loop |
| Compile the simulator to WASM and run it inside the page | No bridge between browser and program | A second WASM build, and the simulator would share the page it is testing |
| Put the simulator in `smartcoaster-bootloader-core` | No new crate | Test code would sit in a crate that is built into the bootloader |
| Leave the tool as it is, and test only where a port is listed | No change to the tool | Whether the tests run would depend on the CI computer |
| Fix all the faults now | Fewer steps | Each changes what users see and needs its own decision. Tests like these should come first |

## Consequences

- Scripts that call the command-line tool on a computer with no serial ports now get an error, as they should.
- Two more CI jobs on every pull request. In the trial the CLI tests took under 1 second and the WEB tests about 2
  seconds each. Building and installing the browser will take longer, and was not measured in CI.
- Node is needed to run the web page tests, but not to build anything.
- The firmware, the protocol, stored data and the web page do not change.

## Benefits

- A change that breaks either tool fails its pull request.
- The page is tested with the WASM module that CI built, so a fault in the build tools is found before publishing.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The fake Web Serial port behaves differently from the browser's | Possible, moderate | It follows the Web Serial specification for closed and broken streams. The manual check for each web page release stays |
| A pseudo-terminal differs from USB serial | Certain, minor | RT-04 and RT-05 cover real USB |
| Browser tests fail at random | Possible, minor | Tests wait for a condition with a time limit, never for a fixed time. Failing tests are not retried |
| The browser download fails | Unlikely, minor | Only the `web` job fails |
| Windows and macOS differ | Possible, moderate | CI still builds the tool on them. Only Linux runs the tests |

## Verification

The tests are written first. The tests for `--port` fail because of today's behaviour. The others describe what the tools
already do, so faults are put into the tools on purpose to check that the tests notice.

| Tests | Requirements |
|---|---|
| **CLI:** a file is sent and the new firmware starts | HOST-01, HOST-02 |
| Progress is shown on a terminal | HOST-01 |
| Unplugged part-way: error and non-zero exit code, old firmware starts | HOST-01, HOST-04 |
| A rejected image gives an error and non-zero exit code. Expected failure, #10 | HOST-04 |
| No firmware file gives an error. Expected failure, #24 | HOST-01 |
| Port choice: given, first listed, none listed. A port that does not exist gives an error | HOST-02 |
| `--log-level` | HOST-02 |
| **WEB:** the latest release and a local file are each sent, and the new firmware starts | HOST-03 |
| Progress rises | HOST-03 |
| A rejected image is reported. Expected failure, #10 | HOST-04 |
| Unplugged part-way: the page says that the upload failed, old firmware starts | HOST-04 |
| The page shows its own version and the latest firmware version | HOST-05 |

- [#50](https://github.com/paulhampson/smart-coaster-fw/issues/50), [#51](https://github.com/paulhampson/smart-coaster-fw/issues/51) and
  [#52](https://github.com/paulhampson/smart-coaster-fw/issues/52) each get a test marked as an expected failure.
- **Not tested:** a real coaster, real USB, the browser's own Web Serial and its port chooser, other browsers, and the
  tool on Windows and macOS.

## Changes to grounding documents

No requirement text or status changes. Applied after approval.

````diff
diff --git a/AGENTS.md b/AGENTS.md
index e2dfd89..06ab9a0 100644
--- a/AGENTS.md
+++ b/AGENTS.md
@@ -127,2 +127,4 @@ Dependencies already in use when this rule was added have not been reviewed.
 | Test a crate that runs on a computer | `cargo test -p smartcoaster-core` (also `smartcoaster-bootloader-core`, `smartcoaster-messages`, `smartcoaster-host-core`, `smartcoaster-shared-utils`, `smartcoaster-test-macros`) |
+| Test the command-line tool | `cargo test -p firmware-loader-cli`, on Linux |
+| Test the web page | `cargo xtask wasm --release` and `cargo build -p smartcoaster-bootloader-sim`. Then, in `web-interface-tests`, `npm ci`, `npx playwright-core install chromium-headless-shell` and `npm test` |
 | Build the firmware | `cargo xtask build application` and `cargo xtask build bootloader` |
@@ -142,2 +144,4 @@ Dependencies already in use when this rule was added have not been reviewed.
     for it. Do not assume it has failed.
+- **Web page module:** `wasm-pack` uses the `wasm-opt` on the `PATH`, if there is one. Version 108, which Ubuntu 24.04
+  installs, makes a module that fails to start with `failed to grow table`. Use a newer one.
 - **Formatting:** all code matches `rustfmt`, and CI checks it. Run `cargo fmt --all` before you commit.
diff --git a/docs/ARCHITECTURE.md b/docs/ARCHITECTURE.md
index d8d8b8c..ff6c037 100644
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ -131,2 +131,3 @@ flowchart TD
     tm["smartcoaster-test-macros<br/>requirement tags on tests"]
+    sim["smartcoaster-bootloader-sim<br/>simulated coaster in update mode, for tests"]
 
@@ -139,2 +140,3 @@ flowchart TD
     blcore --> msgs
+    sim --> blcore
     core --> msgs
@@ -155,2 +157,4 @@ the pin assignments, the flash layout, and the few lines that connect each RP204
 stream and any flash. `smartcoaster-bootloader` gives it the USB connection, the flash partitions and the display.
+`smartcoaster-bootloader-sim` gives it a flash in memory, and a serial port or pipe, so that the host tools can be tested
+without a coaster.
 
@@ -990,2 +994,3 @@ flowchart TD
         ut["unit and component<br/>unit tests, screen images,<br/>firmware transfers"]
+        sys["system<br/>command-line tool tests"]
         fw["build<br/>bootloader, application, size check"]
@@ -993,2 +998,4 @@ flowchart TD
         wasm["build-wasm<br/>web page + latest released firmware"]
+        web["web<br/>tests of the built web page"]
+        wasm --> web
     end
@@ -997,5 +1004,7 @@ flowchart TD
     ut -- "v tag only" --> rel
+    sys -- "v tag only" --> rel
+    web -- "v tag only" --> rel
     fw -- "v tag only" --> rel
     cli -- "v tag only" --> rel
-    wasm -- "web tag only" --> pages["page-release<br/>pages-live branch"]
+    web -- "web tag only" --> pages["page-release<br/>pages-live branch"]
 ```
@@ -1025,4 +1034,5 @@ The application records its version, git commit and tag at build time with the `
   It also compares every screen, including those of the bootloader, with a reference image, and runs whole firmware
-  transfers between the bootloader's download loop and the host session. The application and bootloader crates have no
-  automated tests of their own yet. [VERIFICATION_PLAN.md](VERIFICATION_PLAN.md) describes the full plan.
+  transfers between the bootloader's download loop and the host session. The command-line tool, and the web page in a
+  browser, are run against a simulated coaster in update mode. The application and bootloader crates have no automated
+  tests of their own yet. [VERIFICATION_PLAN.md](VERIFICATION_PLAN.md) describes the full plan.
 
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
index 3274e0c..c39e7e5 100644
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -69,3 +69,4 @@ Three decisions shape the plan:
   ST-6. The `unit and component` job runs all the unit tests (section 3.2), and parts of CT-HMI, CT-RTC, CT-LED, CT-STO
-  and CT-MON. It also compares every screen in section 3.4 with its reference image, and runs XFR.
+  and CT-MON. It also compares every screen in section 3.4 with its reference image, and runs XFR. The `system` job runs
+  CLI, and the `web` job runs WEB.
 - T1 to T6 (section 2) are done. All the application logic is in `smartcoaster-core`, and the bootloader's download loop
@@ -191,3 +192,4 @@ extra command, `sim advance <seconds>`, moves its clock.
 
-**Firmware update and tools.**
+**Firmware update and tools.** `smartcoaster-bootloader-sim` is a coaster in update mode: the real download loop, updater
+and start-up swap, with its flash in memory. After each transfer, the tests check which firmware it would start.
 
@@ -196,3 +198,3 @@ extra command, `sim advance <seconds>`, moves its clock.
 | XFR | Real download loop and real host session joined by an in-memory link | Complete transfer; corrupt, lost, repeated and out-of-order chunks; wrong hash; image of exactly one chunk, one byte over, and too large; link lost at each stage |
-| CLI | `firmware-loader-cli` against a simulated bootloader on a pseudo-terminal | Success; rejection gives an error and non-zero exit code; no port found; options |
+| CLI | `firmware-loader-cli` against a simulated bootloader on a pseudo-terminal | Success; progress; rejection gives an error and non-zero exit code; unplugged part-way; no port found; options |
 | WEB | Web page in headless Chromium (Playwright) with a fake Web Serial port joined to the simulated bootloader | Latest release and local file; progress; rejection; unplugged part-way; version display |
````
