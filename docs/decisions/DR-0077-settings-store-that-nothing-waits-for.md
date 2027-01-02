# DR-0077: Share the settings in a way that no task ever waits for

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2027-01-02 |
| **Approved by** | Paul Hampson, 2027-01-02 |
| **Amendment** | [Amendment 1](#amendment-1-look-for-the-settings-every-200-ms-as-before): Proposed. Waiting for the project owner |
| **Requirements** | NVM-01 and NVM-05, whose statuses do not change |
| **Related** | Fixes [#148](https://github.com/paulhampson/smart-coaster-fw/issues/148). Follows [DR-0069](DR-0069-screen-menu-and-settings-tests.md), whose tests wait 4 s because of this bug, and [DR-0073](DR-0073-always-read-drink-monitor-messages.md) |

## Context

Storing a setting can freeze the coaster. It was seen once, 2.2 s after a start, when a test command and the scale
stored a setting at the same time.

**The cause:**

1. The settings are behind a lock, `SETTINGS_STORE`. The storage task keeps it while it writes a setting to flash.
2. The lock is an async mutex, which remembers only one waiting task. When a second task comes to wait, the first is
   woken. It finds the lock taken, waits again, and so wakes the second. This goes on until the lock is free.
3. The LED and scale tasks run in an interrupt, and so do the test commands of the test image. While two of them wake
   each other, the storage task never gets the processor. So the lock is never free.

```mermaid
sequenceDiagram
    participant S as Storage task<br/>(low priority)
    participant L as Settings lock
    participant A as Scale task<br/>(high priority)
    participant B as LED task<br/>(high priority)
    S->>L: takes it, starts to write to flash
    A->>L: waits
    B->>L: waits
    loop for ever
        L-->>A: woken by B, waits again
        L-->>B: woken by A, waits again
    end
    Note over S: Never runs again,<br/>so never lets go
```

**Is it proven?**

| Where | What was done | Result |
|---|---|---|
| On a computer, with the real settings code | While a save is being written, two tasks save a setting | They woke each other 100,000 times, and the test stopped them there. Neither was done |
| The same | Only one task saves a setting | It waits quietly. Two tasks are needed |
| On a coaster, with unmodified firmware | 90 starts, with a test command that stored a setting again and again while the scale stored its noise figure | No freeze. The two saves have to meet within a few milliseconds |
| On a coaster, with one extra high-priority task that saves the LED brightness every 23 ms | 20 starts without the fix | **14 froze,** until the test command gave up after 3 s. Nearly nothing was logged meanwhile |
| The same | 10 starts with a trial of the fix, between the two halves of those 20 | **None froze** |

So the cause is real on a coaster too. The one freeze in the issue looks the same, but what caused that one cannot be
proven afterwards.

**It can happen in a release.** The LED task saves the LED brightness, and the scale task saves its noise figure and
the calibration. They would have to do so within the same few milliseconds, so it is rare. Nothing would end it but
turning the power off. In the test image, a test command gives up after 3 s, which ends it.

**Letting go of the lock before the write is not enough.** An interrupt can come while the storage task holds the lock,
however short that is. If two tasks then want the lock, they freeze the coaster in the same way, only less often.

## Decision

`SETTINGS_STORE` becomes a blocking mutex, which a task holds only for a moment with interrupts off. No task ever waits
for it. The compiler refuses code that would keep it during an `.await`, such as a flash write.

- **Saving:** the storage task takes one change out of the store, writes it to flash without the store, and then notes
  the result in the store.
- **Reading during a write:** a task gets the new value at once. Until now it waited for the write. If the write fails,
  the old value comes back and the error is logged, as today.
- **A newer change during a write** waits for its turn and is written next. The last change always wins.
- **At the start,** the storage task reads the settings from flash one by one. A task that needs a setting looks every
  5 ms whether they are all there. Until now it looked every 200 ms or 5 ms, depending on whether the lock was free.
- **The on-target tests no longer wait 4 s** after a start. `wait_until_scale_is_ready` goes. The tests that set the
  clock relied on that time for one more thing, the coaster's first reading of its clock. They now wait for exactly
  that.

## User interface

None. No screen, LED pattern, web page or tool output changes.

## Why this option

- It removes the cause, not only the case that was seen. There is nothing left to wait for.
- The compiler keeps it that way.
- It needs no new dependency.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | A coaster in use can freeze, and the on-target tests keep their waits |
| Keep the async mutex, but let go of it before the flash write | Smallest change, and the first idea in the issue | Makes it rarer, but does not remove it, as shown above |
| A lock that remembers several waiting tasks, such as the `Semaphore` in `embassy-sync` | Waiting is fair and quiet | Tasks would still wait for flash writes. It needs a limit for the number of tasks, and code around it to protect the data |
| Look every 5 ms whether the lock is free, as tasks do at the start | Small, and already used in one place | Each new use could forget it. Tasks would still wait for flash writes |
| Give the storage task a higher priority | Nothing could keep it from running | Flash work would hold up the LEDs, the scale and input |

## Consequences

- **Code:** `settings_store.rs` and `accessor.rs` in `smartcoaster-core`. The way that tasks read and save settings
  does not change for them.
- **The other two stores stay as they are.** Of the tasks that run in an interrupt, only the test commands use
  `LOG_STORE` and `NV_STORAGE`, so there are never two of them. A new rule in the architecture says what to look out
  for.
- **Documents:** the architecture and the verification plan, as below.
- **Stored data, update protocol, dependencies:** no change.

## Benefits

- This freeze cannot happen any more.
- The LED, scale and display tasks no longer wait for flash writes when they read a setting.
- The on-target tests are shorter, and use the coaster from the first second, as a user can.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Interrupts are off for too long | Unlikely, minor. It is for a look at 12 entries or a short copy. A flash write turns interrupts off for far longer | HT-02 stores settings all the time and checks the scale's timing. It runs on the test coaster |
| A change is lost or an old one wins when two come close together | Unlikely, moderate | The new test changes a setting while an older change is being written. The existing tests cover many changes, failed writes and lost power |
| The on-target tests meet another bug in the first seconds | Possible, minor | The whole suite runs on the test coaster before the change is finished |

## Verification

**Written first, and must fail on the code of today:**

| Test | What it shows | Requirements |
|---|---|---|
| CT-STO, new | While a save is being written, two tasks of a higher priority save and read settings. Both are done at once, and every last value is in flash afterwards, also of the setting that was being written | NVM-01, NVM-05 |

A shorter version, which only saves, failed on the code of today and passed with a trial of this change. All tests of
`smartcoaster-core` passed with the trial too, and so did the on-target tests without the wait on the simulated coaster.

The test covers an interrupt during the flash write. It cannot cover one during the short time that the store is held.
There, the proof is that the code has nothing to wait for.

**An existing test changes,** which needs approval with this record: in `settings_while_storage_is_busy.rs`, the code
that runs two tasks like an interrupt does moves to `tests/common`, so that the new test can use it too. What is
checked stays the same.

**On a coaster,** through bench jobs: the whole on-target suite, with no 4 s waits. The trial above has already been
run with the fix. It is not part of the suite, because it needs the extra task.

## Changes to grounding documents

**ARCHITECTURE.md**, section 5.3, in the diagram:

```diff
-    subgraph stores["Static stores, async mutex"]
+    subgraph stores["Static stores, each with a mutex"]
```

and after "numbers are usable queue slots; `heapless` queues hold one less than their declared size.":

```diff
+No task ever waits for `SETTINGS_STORE`. It is a blocking mutex, held for a moment with interrupts off, and never during
+flash work. The storage task takes a change out, writes it, and then notes the result. Meanwhile, tasks read the new value.
+`LOG_STORE` and `NV_STORAGE` are async mutexes, for which tasks can wait.
```

Section 10, after "Keep critical sections and blocking calls short":

```diff
+- **Never let two high-priority tasks wait for the same async mutex.** It remembers only one waiting task, so two wake each
+  other in a loop until it is free. If a low-priority task holds it, that task never runs again, and the coaster hangs. Use
+  a blocking mutex for what several tasks share.
```

**VERIFICATION_PLAN.md**, section 3.3, CT-STO, after "many settings changed while the log is cleared or entries are
moved;":

```diff
+settings read and saved by two high-priority tasks while another is being written;
```

REQUIREMENTS.md and UI_SPECIFICATION.md do not change.

## Amendment 1: Look for the settings every 200 ms, as before

*Status: Proposed 2027-01-02. Waiting for the project owner.*

**What was found.** The record says that a task that needs a setting at the start looks every 5 ms whether the settings
have been read. That makes the tasks start up to 200 ms sooner than today. Two tests on the simulated coaster then fail,
because everything after the start happens at a slightly different moment:

| Test | What happened |
|---|---|
| A day of drinks | Two of its pictures show another number. At 22:00 it is 135 ml instead of 134 ml, because the figure was worked out at another second of the same minute |
| Input just after the first start | The coaster started update mode, as it should, but before it had answered the command that pressed the button |

Neither shows a fault of the coaster. But this change is not meant to alter the start.

**Decision.** A task looks every 200 ms, as it does today. This replaces the sentence about 5 ms in
[the decision](#decision). No test and no picture changes. In a trial, both tests and all tests of `smartcoaster-core`
passed.

**User interface.** None.

| Alternative | Why it was not adopted |
|---|---|
| Keep 5 ms, and change the two tests and the pictures | It alters the start and the tests for no benefit to this fix |
| 200 ms until the storage task begins to read the settings, then 5 ms | The same as today in every case, but more code for a few milliseconds of reading |

**Risk.** Unlikely, minor: a task that looks while the settings are being read waits up to 200 ms longer than today. The
on-target tests check that the wait screen appears within 5 s.

**Changes to grounding documents.** None.
