# DR-0029: Debounce each input line separately, and count only whole encoder steps

| | |
|---|---|
| **Status** | Approved, with an [amendment](#amendment-a-step-whose-order-is-not-known-is-ignored) |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Requirements** | SET-01, from Partial to Implemented |
| **Related** | Issues [#58](https://github.com/paulhampson/smart-coaster-fw/issues/58) and [#59](https://github.com/paulhampson/smart-coaster-fw/issues/59). UI specification, section 2.1. Verification plan, section 3.3 |

## Context

The input code has two faults:

- **Lost input (#58).** It waits for the button and the encoder together, and whichever comes first cancels the other. A
  step within 4 ms of a press or release makes the button lose it. A press or release can also lose the step.
- **Invented input (#59).** It reports a step at the first edge on either line. A spike of 1 ms counts as a step, and so
  does turning part of a step and back.

Four tests already show the faults on a computer, marked as expected failures. Neither fault has been reproduced on a
coaster.

**What limits the choice:**

- Waiting for a step to finish takes longer than reporting its first edge. Quick turning must not lose more steps than
  now.
- The code waits for *edges*. An edge that comes between two waits is lost, however short the gap is.
- In `embassy-rp` 0.8.0, a wait that is cancelled leaves its interrupt on. The next wait on that pin can then end on the
  wrong edge.

## Decision

Each of the three lines gets its own debouncer, which remembers its state. The button and the encoder are waited for
separately, so neither can cancel the other. A step counts once both lines have settled at the other level.

```mermaid
flowchart LR
    btn["Button line"] --> d1["Debouncer"] --> press["Changed?<br/>Send press or release"]
    clk["CLK line"] --> d2["Debouncer"] --> both
    dt["DT line"] --> d3["Debouncer"] --> both{"Both at the level<br/>opposite to the<br/>last whole step?"}
    both -- no --> wait["Send nothing"]
    both -- yes --> dir["Send one step. The line that<br/>moved first gives the direction"]
```

- **Debouncer:** remembers the last settled level, any change that is still settling, and when that change began. It can
  be cancelled at any point and called again without losing anything.
- **Levels, not edges:** it waits for the level opposite to the last one it saw. A change between two waits is then seen
  at once, and an interrupt left on by a cancelled wait does no harm.
- **Encoder:** remembers the level of the last whole step. A spike never settles. Part of a step and back ends at the
  level where it began. Neither counts.
- **Direction:** comes from when each line began to move, not from when it settled, so a bouncing first line does not
  reverse it.
- **Debounce time:** stays at 4 ms.
- **At start-up:** the first settled levels are the starting point and send nothing. A button that is already held must
  be let go before it counts, as now.

The other functions of `Debouncer` have no users and are removed.

## User interface

No screen, LED, web page or tool output changes, so there is no picture. Input behaves differently in these ways:

| Input | Now | After |
|---|---|---|
| Press or release with a step within 4 ms | One of them can be lost | Both count |
| Spike on an encoder line | Counts as a step | Ignored |
| Part of a step and back | Counts as a step | Ignored |
| One whole step | Acts when the first line moves | Acts 4 ms after the second line stops bouncing |
| Quick turning | Steps are lost or reversed above about 100 to 140 a second | All counted up to about 200 a second |

## Why this option

It was tried on a computer, against the present code, with the same fake pins. The trial code is not in this branch.

- All four tests for the two issues passed, and so did all the other input tests.
- 100 clockwise steps were turned at several speeds, without bounces:

| Steps a second | Second line follows after | Now: right / reversed | Trial: right / reversed |
|---|---|---|---|
| 100 | 5 ms | 100 / 0 | 100 / 0 |
| 111 | 5 ms | 1 / 50 | 100 / 0 |
| 143 | 2 ms | 100 / 0 | 100 / 0 |
| 167 | 5 ms | 1 / 0 | 100 / 0 |
| 200 | 2 ms | 1 / 33 | 100 / 0 |

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | Input is lost and invented |
| Wait for the button and encoder separately, and change nothing else | Smallest fix for #58 | Does not fix #59 |
| Report a step once neither line has moved for 4 ms, as #59 suggests | Less to remember | Each step needs both lines still at the same time, which limits the speed to about what it is now. Beyond that, two quick steps would look like none |
| Follow the order of the four line states, with no debounce time | No speed limit | SET-01 asks for debouncing. A first line that bounces while the second one moves gives the wrong direction |
| A shorter debounce time | Faster | Less protection against bounces. The bounce time of this encoder has not been measured |

## Consequences

- `debouncer.rs`, `debounced_rotary_encoder.rs` and `inputs.rs` in `smartcoaster-core` change. The application and the
  simulated coaster use them as before.
- Stored data, the bootloader, the update protocol and the host tools do not change.
- There are no new dependencies.

## Benefits

- Pressing while turning no longer loses either one.
- Electrical noise and a nudge of the knob no longer move the menu.
- Quick turning is more accurate.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A step feels late | Unlikely, minor | The delay is a few milliseconds. The display redraws much less often than that |
| A knob that rests between two steps counts the step only when it is finished | Possible, minor | This is what "whole steps" means. The direction is still right |
| A line that bounces for longer than each level lasts still loses steps when turned very quickly | Possible, minor | As now. SET-01 has no speed limit, and the UI specification gives the practical one |
| Waiting for levels behaves differently on the RP2040 than on fake pins | Unlikely, serious | The driver was read: it has one wait for each pin and turns the interrupt off when it fires. Check it on the test coaster before the change is released |

## Verification

**CT-HMI**, `input.rs` in `smartcoaster-core` (SET-01). These fail today:

- The four tests for #58 and #59 lose their expected-failure marks. Without the marks they are seen to fail first.
- New: every step counts at 200 steps a second, in both directions.
- New: a spike on the second line, during a step, does not count.

These pass today and must still pass. They are added because the code that they cover is rewritten:

- The direction is right when the first line is still bouncing as the second one moves.
- A button held at start-up sends nothing until it is let go and pressed again.

The simulated coaster's tests, including SIM-SOAK, are run too.

**On the test coaster**, with the release build: turn the encoder and press the button over SWD, as in
[DR-0020](DR-0020-encoder-input-override.md), and compare the counts in test mode. This includes steps that start within
4 ms of a press, and a spike. A real knob, with real bounces, is not covered by this.

## Changes to grounding documents

**Requirements**, section 5:

```diff
-| SET-01 | All functions shall be usable with one rotary encoder and its push button, with both debounced. | Partial | `CORE/hmi/inputs.rs`. A press or release can be lost if the encoder moves within 4 ms of it. See [#58](https://github.com/paulhampson/smart-coaster-fw/issues/58). A spike, or part of a step, counts as a whole encoder step. See [#59](https://github.com/paulhampson/smart-coaster-fw/issues/59). |
+| SET-01 | All functions shall be usable with one rotary encoder and its push button, with both debounced. | Implemented | `CORE/hmi/inputs.rs` |
```

**Architecture**, the table of tasks:

```diff
-| `hmi_input_task` | `hmi_input_handler` | Encoder or button edges, debounced for 4 ms |
+| `hmi_input_task` | `hmi_input_handler` | A new level on an encoder or button line. Each line is debounced separately for 4 ms |
```

**Verification plan**, section 3.3:

```diff
-| CT-HMI | Debouncer and encoder | Clean and bouncing edges; both directions; turning at up to 100 steps per second; long press; button and encoder used together |
+| CT-HMI | Debouncer and encoder | Clean and bouncing edges; spikes and part steps; both directions; turning at up to 200 steps per second; long press; button held at start-up; button and encoder used together |
```

**UI specification**, section 2.1:

```diff
-- Each encoder step counts as one. Turning faster does not speed up changes. Above about 100 steps a second, steps are
-  missed.
+- Each whole encoder step counts as one. Part of a step and back does not count. Turning faster does not speed up
+  changes. Above about 200 steps a second, steps are missed.
```

## Amendment: a step whose order is not known is ignored

| | |
|---|---|
| **Status** | Approved. Paul Hampson chose to ignore the step, for flash writes on 2026-12-31 and for bounces on 2027-01-01 |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2027-01-01 |

The direction of a step comes from the line that moved first. In two cases that is not known:

- **Flash work.** A flash write or erase turns interrupts off. If both lines move in that time, the input code sees both
  changes at once afterwards.
- **Long bounces.** A line moves, goes back, and moves again, and the other line moves in between. If it only bounced, it
  moved first. If the first move was a spike, it moved last. When it is back for about 2 ms, both look the same. On the
  test coaster, guessing sent 3 of 120 such inputs in the wrong direction.

The rest of the decision stays the same.

### Decision

- If the two lines are seen to move less than 0.5 ms apart, their order is not known. The step is ignored.
- How long a line was back shows what it was:

  | Time at the old level | Taken as |
  |---|---|
  | Up to 1 ms | A bounce or a spike. The line moved before it |
  | More than 1 ms, less than 3 ms | Not clear. Both times are kept |
  | 3 ms or more | A real return. The next move is a new one |

  If both times give the same order, the step counts. If not, it is ignored.
- The next step counts as usual, from the level where the ignored one ended.
- 0.5 ms is far more than the few microseconds between looking at the two lines, and less than a hand can manage. At 200
  steps a second, evenly spaced lines move 2.5 ms apart.

### Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Count the step, with a direction that may be wrong | No step is lost | The menu can move the wrong way. That is worse than not moving |
| One limit of 2 ms between a bounce and a real return | Fewer steps are lost | This was tried. Close to the limit, a step can go the wrong way |
| Ignore it only if both times are exactly the same | No time limit to choose | The two lines are looked at one after the other, so the times differ slightly |

### Risks

- Steps are lost when one line goes back for 1 to 3 ms while the other one moves. In a slow turn, the bounces end before
  the other line moves, so nothing is lost.
- A spike that ends less than 1 ms before the same line really moves can still give the wrong order. So can a line that
  bounces at the moment when interrupts come back on. Both are very unlikely.
- The bounces of a real knob have not been measured.

### Verification

**CT-HMI**, `input.rs` in `smartcoaster-core` (SET-01):

- New, and fail before the change: both lines change at once, and 0.05 ms apart. The step is ignored, and the next one
  counts in the right direction.
- New, and fails before the change: the first line goes back for 1.5 to 2.5 ms while the second one moves. The step is
  ignored.
- New, and passes before and after: steps with 1 ms between the lines all count.
- Random quick turns at 200 steps a second, with bounces of up to 1.5 ms, are never counted in the wrong direction.
- Changed: in the test for a first line that bounces past the second one, the line goes back for 1 ms instead of 2 ms.

A step during a real flash write is not tested on a coaster.
