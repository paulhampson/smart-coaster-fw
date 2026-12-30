# DR-0022: Keep the chosen monitoring layout and save it when there is room

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Requirements** | DSP-02, from Partial to Implemented. DSP-08, whose status does not change |
| **Related** | Issue [#11](https://github.com/paulhampson/smart-coaster-fw/issues/11). Open item OI-0013. Verification plan, sections 3.3, 4.2 and 9. Follows [DR-0015](DR-0015-simulated-coaster-and-system-tests.md) |

## Context

Each encoder step on the monitoring screen saves the new layout, and panics if the save is refused. A save is refused
when the settings queue, which has room for four, is full.

The storage task empties the queue every 200 ms, but not while it reads the log, which it does each minute. During that
read, five steps at any speed are enough. The coaster then stops until it is restarted.

The bug has been reproduced on a computer. With the real display manager and settings store, and a storage task that is
busy, the fifth step panics with `SaveQueueFull`. It has not been reproduced on a coaster.

All other code that saves a setting already logs a refused save and carries on.

## Decision

The monitoring screen remembers that its layout is not saved yet, and tries again until the save is accepted.

```mermaid
flowchart LR
    turn["Encoder step"] --> change["Change the layout<br/>and mark it unsaved"] --> pass
    pass["Each pass of the display loop,<br/>at least every 200 ms"] --> q{"Unsaved?"}
    q -- no --> pass
    q -- yes --> save{"Is the save<br/>accepted?"}
    save -- yes --> clear["Clear the mark"] --> pass
    save -- "no, queue full" --> pass
```

- `MonitoringScreen` only marks the layout. `DisplayManager::run` asks it to save after each message or tick.
- Only the latest layout is tried again. The ones passed on the way are not needed.
- It also tries again after the user has opened another screen.
- When there is room, the layout is saved at the first try, as now.

**Faster turning in tests.** The test command `enc` always turns at 10 steps per second, which is too slow to show this
bug in the simulated coaster. It gets an optional speed: `enc <n> [speed]`, from 1 to 50 steps per second. Without it, the
speed is still 10. SIM-SOAK then turns at random speeds, which removes the limit that OI-0013 lists for this issue.

## User interface

None. The screens, LEDs, web page and command-line tool look the same. The only difference is that the coaster no longer
stops.

## Why this option

- The layout on the screen is always the one that is saved in the end, so DSP-08 also holds after quick turning.
- It adds no delay when there is room, so nothing else changes.
- It is small: one field, one function and one call.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | The coaster can stop while someone uses it |
| Only log the refused save, as the settings menu does | Smallest change | The last layout can be the one refused. After a power cycle, the coaster would show an older one |
| Save once the encoder has stopped for a moment, as the issue suggests | Fewer flash writes when passing several layouts | Every choice is saved later, so it is lost more often if the power is cut. It still has to try again if the queue is full |
| Wait inside the save until there is room | No choice is refused | The display would freeze for as long as the log read takes |
| A longer queue | One number to change | Moves the limit but does not remove it. Uses more RAM |
| Leave `enc` at 10 steps per second | No change to the verification plan | The simulated coaster could not show this bug, and the limit in OI-0013 would stay |

## Consequences

- `monitoring/mod.rs` and `display.rs` in `smartcoaster-core` change, and so does the `enc` command in `test_cli`.
- Stored data, the update protocol and the host tools do not change. The release application has no `enc` command.
- OI-0013 stays open for #7, without the part about #11.
- Turning back from the first layout still relies on subtraction wrapping round. That is OI-0009, and is not changed here.

## Benefits

- Turning the encoder quickly can no longer stop the coaster.
- Tests can turn the encoder quickly, in the simulated coaster now and on a real one later.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The power is cut before the save is accepted, and the last layout is lost | Unlikely, minor | It is a short time, and today the coaster stops instead |
| Quick layout changes fill the queue, so another setting saved at that moment is refused | Unlikely, minor | The same as today. Changing another setting takes longer than emptying the queue, except during a log read |
| The faster soak test finds another fault | Possible | Report it as a new issue. Do not hide it by going back to a slower speed without asking |

## Verification

Written first, and seen to fail with the panic:

- **CT-APP**, `layout_change.rs` in `smartcoaster-core` (DSP-02, DSP-08): turns eight steps while the storage task is busy.
  The right layout is shown. Once the storage task runs again, that layout is in flash. The same when the user opens the
  settings before there is room.
- **SIM-SET** (DSP-02, DSP-08): turns quickly in the simulated coaster, restarts it, and checks the layout.

Then:

- **SIM-CLI:** `enc` with a speed, and with speeds that are refused.
- **SIM-SOAK** (DSP-02): turns at random speeds up to 50 steps per second.

Not covered: a coaster with a real log read. The test commands do not run on a coaster yet.

## Changes to grounding documents

**Requirements**, section 4:

```diff
-| DSP-02 | The user shall be able to switch between monitoring screens by turning the encoder. | Partial | Works, but turning quickly can crash the device. See [#11](https://github.com/paulhampson/smart-coaster-fw/issues/11). |
+| DSP-02 | The user shall be able to switch between monitoring screens by turning the encoder. | Implemented | `monitoring/mod.rs` |
```

**Architecture**, section 7.6, after the line about the four free slots:

```diff
 - The queue has four free slots. When it is full, `save_setting` returns `SaveQueueFull` and sends no message.
+  Callers must not panic. Most log it and drop the change. The monitoring screen tries again until its layout is saved.
```

**Verification plan**, section 3.3, CT-APP:

```diff
-| CT-APP | Application state machine | Every transition in the architecture document; every input in every state; 30 minutes in settings with monitoring still running |
+| CT-APP | Application state machine | Every transition in the architecture document; every input in every state; 30 minutes in settings with monitoring still running; quick layout changes while the storage task is busy |
```

**Verification plan**, section 4.2:

```diff
-| `enc <n>` | Turn the encoder `n` steps, at 10 steps per second; negative is anticlockwise |
+| `enc <n> [speed]` | Turn the encoder `n` steps; negative is anticlockwise. The speed is 1 to 50 steps per second, or 10 if left out |
```

**Verification plan**, section 9:

```diff
-| DSP-02 | CT-APP, SIM-SOAK | HT-07, HT-08 |
+| DSP-02 | CT-APP, SIM-SET, SIM-SOAK | HT-07, HT-08 |
-| DSP-08 | CT-STO, SIM-SET | HT-07 |
+| DSP-08 | CT-APP, CT-STO, SIM-SET | HT-07 |
```

The UI specification does not change.
