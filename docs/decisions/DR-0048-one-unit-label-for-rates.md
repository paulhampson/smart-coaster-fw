# DR-0048: Use ml/hour as the unit label on every monitoring screen

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-31 |
| **Approved by** | *Waiting for the developer* |
| **Requirements** | DSP-03. Its status does not change |
| **Related** | Issue [#20](https://github.com/paulhampson/smart-coaster-fw/issues/20). Verification plan, test UI-MON. Follows [DR-0033](DR-0033-number-layout-on-monitoring-and-target-screens.md), which set the layout of these labels |

## Context

Rates have two unit labels. Monitoring screen 1 shows `ml/hr`. Monitoring screens 2 and 3 and the hourly target screen
show `ml/hour`. The diagnostic layout also uses `ml/hr`, but the encoder cannot select it.

## Decision

Show `ml/hour` on monitoring screen 1 and on the diagnostic layout. Positions and fonts do not change.

## User interface

All the pictures come from the screen code, run on a computer.

| Screen | Now | After |
|---|---|---|
| Monitoring screen 1 | ![The average is in "ml/hr"](../images/decisions/DR-0048-average-before.png) | ![The average is in "ml/hour"](../images/decisions/DR-0048-average-after.png) |
| Monitoring screen 1, five-digit values | ![The average is in "ml/hr"](../images/decisions/DR-0048-maximum-before.png) | ![The average is in "ml/hour", and all of it fits](../images/decisions/DR-0048-maximum-after.png) |
| Diagnostic layout, which cannot be selected | ![The rate is in "ml/hr"](../images/decisions/DR-0048-debug-before.png) | ![The rate is in "ml/hour"](../images/decisions/DR-0048-debug-after.png) |

With the vessel removed, monitoring screen 1 changes in the same way.

## Why this option

Most screens, the requirements and the UI specification already use `ml/hour`. It fits: it is as wide as `average`, which
is on the line above it.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | The same unit keeps two names |
| Use `ml/hr` everywhere | Shorter | Changes more screens, and differs from the requirements |
| Use `ml/h`, the standard symbol | Shortest | Changes every screen that shows a rate, and is less plain to read |
| Leave the diagnostic layout as it is | One line less to change | It would be wrong if the layout is ever made available |
| Change the debug log messages too | The same unit in the logs | Only developers see them, through a debug probe. They are not screens |

## Consequences

- `monitoring_screen_1.rs` and `monitoring_screen_debug.rs` in `smartcoaster-core` change.
- Reference images change: the 8 images of monitoring screen 1, and the 4 images of the simulated day that show it. There
  is one new image, of the diagnostic layout.
- Stored data, the update protocol, the host tools and dependencies do not change.

## Benefits

- A rate has the same unit label on every screen.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The longer label does not fit | Very unlikely. Values of five digits fit, as shown above | The reference images include five-digit values |

## Verification

The tests are changed first, and seen to fail.

- **UI-MON (DSP-03):** the reference images show `ml/hour` on monitoring screen 1. A new image covers the diagnostic layout,
  which no test draws today. The test reaches it through the stored layout number.
- **SIM-DAY:** the 4 images of the simulated day that show monitoring screen 1 change in the same way.
- No other reference image may change.

## Changes to grounding documents

None in the requirements or architecture.

In the verification plan, section 3.4, the subject of UI-MON:

```diff
-| UI-MON | The five monitoring layouts, with typical, zero, maximum and over-target values |
+| UI-MON | The five monitoring layouts, with typical, zero, maximum and over-target values, and the diagnostic layout, which cannot be selected |
```

In the UI specification:

- Section 5.2, table of labels:

  ```diff
  -| `average ml/hr`, `average ml/hour` | Average rate for the day | 1, 2 |
  +| `average ml/hour` | Average rate for the day | 1, 2 |
  ```

- Sections 5.1 and 5.2, the pictures of monitoring screen 1 (`mon-1.png` and `mon-removed.png`): the label is `ml/hour`, as
  shown above.
