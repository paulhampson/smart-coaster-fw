# DR-0076: Update the timer queue library, so that the screen stays quick to react

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2027-01-02 |
| **Approved by** | Paul Hampson, 2027-01-02 |
| **Requirements** | DSP-18 |
| **Related** | Issue [#153](https://github.com/paulhampson/smart-coaster-fw/issues/153). Dependency review: [embassy-time-queue-utils](../dependency-review/embassy-time-queue-utils.md). [DR-0053](DR-0053-faster-screen-redraw.md) added the wait that sets the fault off. Architecture, sections 3.1 and 10. Verification plan, sections 3.3 and 8.1 |

## Context

After some time, the screen can become slow to react, and it stays slow until a restart. Input then took up to 0.29 s to
show on a coaster. DSP-18 allows 0.2 s.

The cause is a fault in `embassy-time-queue-utils` 0.3.0, the library that keeps the list of timers on the coaster. The
display task waits for two timers at once: its tick every 200 ms, and a redraw that was put off. When no redraw is put off,
the second timer never ends.

```mermaid
sequenceDiagram
    participant D as Display task
    participant Q as Timer queue
    D->>Q: Wake me at the next tick
    Note over Q: The tick is due.<br/>The task leaves the queue
    D->>Q: Wake me never
    Note over Q: 0.3.0 takes the task out of the queue again,<br/>but still marks it as queued
    D->>Q: Wake me at the next tick
    Note over Q: "Already queued", so it is<br/>not added. No timer of this<br/>task ever ends again
```

From then on, the screen is redrawn only when something else wakes the task, such as an input or the next second of the
clock. An input just after a redraw waits for that too. Nothing but a restart repairs it. The tick must fall due in the
few microseconds between the two requests, so it happens by chance, and sooner with more input.

The project corrected this in 0.3.1, which was withdrawn, and 0.3.2 has the correction. `embassy-time` 0.5.0 and
`embassy-rp` 0.8.0, which we use, both accept 0.3.2.

No test on a computer can find this today. Their tests use a different timer queue from the same library, which does not
have the fault.

## Decision

Update `embassy-time-queue-utils` from 0.3.0 to 0.3.2 in `Cargo.lock`, and test the display task with the coaster's own
executor and timer queue.

1. **Library.** Only its entry in `Cargo.lock` changes. It now uses `heapless` 0.9.2, which is there already, and no package
   is added. The application, the test image and the bootloader all get it.
2. **Test.** A new crate for tests only, `smartcoaster-timer-tests`, runs the real `DisplayManager` with the Embassy
   executor and the same timer queue as the coaster. Its clock is a fake that moves on a little each time a task sets a
   timer, so that a tick can fall due in between, as on a coaster.
   - **Why a new crate:** Cargo joins the features of everything that it builds in one command. The tests of the other
     crates turn on the other timer queue and a clock of their own. This crate is therefore tested with its own command,
     in the same CI job.
   - **Dependencies:** it names `embassy-executor`, `embassy-time-driver` and `embassy-time-queue-utils` directly, for
     tests only. All three are in the firmware already.

`DisplayManager` does not change.

## User interface

None. The screens, and the times between redraws, are as they were meant to be.

## Why this option

- It corrects the cause, for every task and for both images, not only the one place that is known to set it off.
- It is the correction made by the library's own project.
- The test runs the real code and the real library together, so it also fails if either brings the fault back.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work, no risk | DSP-18 is not met once the fault has happened, and the coaster has to be restarted |
| Do not wait for a timer that never ends in `DisplayManager` | No change to a library. In a trial, the new test passed with this alone | The fault stays in the library. Any task that waits for such a timer in future would stop in the same way, and nothing would warn us |
| Do both | The display would be safe even with the old library | The second change would have no effect with a correct library, and would need a comment to explain it. The test already guards against the old library |
| Update all Embassy crates | The newest versions of everything | A much larger change, with new interfaces in both images. Not needed for this |
| Test only the library's queue | Smaller test | It would not show that the screen works |
| Test only on a coaster | The real thing | The fault comes by chance, in some runs and not in others. CI could not guard against it |

## Consequences

- One more crate in the workspace, one more test command in CI, and one more in `AGENTS.md`.
- The bootloader changes too, in its next release. Coasters in use keep their bootloader, which does not wait for timers
  that never end, so they do not need it.
- Stored data, the update protocol, the host tools and pins do not change.
- The on-target test HT-08 (#151) waits for this change.

Measured with release builds:

| | Flash, 0.3.0 | Flash, 0.3.2 | Static RAM |
|---|---|---|---|
| Application | 268,244 bytes | 268,444 bytes | 38,348 bytes, no change |
| Bootloader | 62,208 bytes | 62,236 bytes, of 65,280 | 12,668 bytes, no change |

## Benefits

- The screen stays quick to react, however long the coaster runs.
- CI tests a task with the coaster's own executor and timer queue for the first time.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The new version has a fault of its own, which affects every timer | Unlikely, serious | The difference between the versions was read. In the queue that we use, it is one added line and a function split in two. The whole on-target suite is run on a coaster |
| The fake clock does not behave as the real one does | Possible, minor. The test could miss a fault | It uses the queue in the same way as the driver in `embassy-rp`, and it shows the fault that was seen on a coaster |
| Someone tests the new crate together with others | Possible, harmless | It then does not link, because there are two clocks. It cannot pass with the wrong queue |

## Verification

| Test | Requirement | Seen in a trial |
|---|---|---|
| **CT-DSP:** the encoder is turned 10 steps a second for 40 s, with each step 5 µs closer to the tick than the one before. After that, the regular redraws still come, and a step in the pause after a redraw is on the screen within 200 ms | DSP-18 | Fails with 0.3.0: no regular redraw. Passes with 0.3.2 |

All other tests are run again, and the firmware is built and measured.

**On a coaster, through the bench,** with the final commit: the whole on-target suite. HT-08, which found the fault, is not
in `main` yet, so a run of it with this change is a trial, if the test program from #151 works with this test image.

**Not tested:** the bootloader with this library, in update mode on a coaster, unless the on-target suite covers it.

## Changes to grounding documents

The requirements and the UI specification do not change. Applied after approval.

````diff
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ section 3.1, diagram
     ot["smartcoaster-on-target<br/>tests on a real coaster"]
+    tt["smartcoaster-timer-tests<br/>tests with the coaster's executor and timer queue"]
@@
     ot -- "test commands" --> appsim
+    tt --> appcore
@@ section 3.1, at the end
+`smartcoaster-timer-tests` holds only tests. They run a task with the executor and the timer queue that the coaster uses.
+The tests of the other crates use a simpler timer queue, which works without that executor. Cargo can build only one of
+the two at a time, so test this crate with a command of its own.
@@ section 10, "Testing"
-  It runs each task of the application by itself with a virtual clock, and stops the storage part-way
+  It runs each task of the application by itself with a virtual clock, and the display task also with the coaster's
+  executor and timer queue. It stops the storage part-way
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ section 2, "Virtual clock"
   60-second timer in about 2 ms.
+  It uses a different timer queue from the coaster's. A test that needs the coaster's own goes in
+  `smartcoaster-timer-tests`, which has its own fake clock and is tested with a command of its own.
@@ section 3.3
-| CT-DSP | Display manager and changed rows | An input just after a redraw is shown once 33 ms have passed; several share one redraw; only changed rows and one more are sent; a disturbed row and a failed write are repaired; it says when the display turns off and on |
+| CT-DSP | Display manager and changed rows | An input just after a redraw is shown once 33 ms have passed; several share one redraw; redraws go on after input at any time, with the coaster's executor and timer queue; only changed rows and one more are sent; a disturbed row and a failed write are repaired; it says when the display turns off and on |
--- a/AGENTS.md
+++ b/AGENTS.md
@@ "Working in the code"
 | Test a crate that runs on a computer | ... |
+| Test the display task with the coaster's timer queue | `cargo test -p smartcoaster-timer-tests`. Do not name another crate in the same command |
--- a/.github/workflows/rust.yml
+++ b/.github/workflows/rust.yml
@@ job "unit and component"
           --package smartcoaster-test-macros
+      # By itself, because the crates above use another timer queue
+      - name: Run tests with the coaster's timer queue
+        run: cargo test --no-fail-fast --package smartcoaster-timer-tests
````
