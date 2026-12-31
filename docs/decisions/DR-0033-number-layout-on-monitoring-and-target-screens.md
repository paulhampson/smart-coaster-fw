# DR-0033: Put the total's label on two lines on monitoring screen 1, and centre the target

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31, who chose the two-line label over the narrower font first proposed |
| **Requirements** | DSP-03, TGT-02. Their status does not change |
| **Related** | Issues [#38](https://github.com/paulhampson/smart-coaster-fw/issues/38) and [#39](https://github.com/paulhampson/smart-coaster-fw/issues/39). Verification plan, tests UI-MON and UI-SET, and section 8.3. Follows [DR-0010](DR-0010-display-recorder-and-golden-images.md) |

## Context

Two screens put a number in the wrong place.

- **Monitoring screen 1 (#38):** the end of `ml today` is cut off when the day's total is 10,000 ml or more. There are 86
  pixels to the right of the cup. Five digits in the 9-pixel font take 45, the gap 5 and the label 40, which makes 90.
- **Daily and hourly target (#39):** the number and its unit are 8 pixels, one character, right of centre. The code starts
  one digit too far along, and moves the unit by the same amount.

## Decision

- **Monitoring screen 1:** put the label of the total on two lines, `today` over `ml`, like the label of the average above
  it. The line then needs 75 pixels with five digits. This applies to every total. The fonts do not change.
- **Target screens:** move the number and its unit 8 pixels left, so that the line is centred.

## User interface

All the pictures come from the screen code, run on a computer.

| Screen | Now | After |
|---|---|---|
| Monitoring screen 1, usual total | ![The label "ml today" on one line](../images/decisions/DR-0033-typical-before.png) | ![The label "today ml" on two lines](../images/decisions/DR-0033-typical-after.png) |
| Monitoring screen 1, total of 10,000 ml or more | ![The end of "ml today" is cut off](../images/decisions/DR-0033-total-before.png) | ![All of the label "today ml", on two lines](../images/decisions/DR-0033-total-after.png) |
| Daily target | ![The number is right of centre](../images/decisions/DR-0033-daily-before.png) | ![The number is centred](../images/decisions/DR-0033-daily-after.png) |
| Hourly target | ![The number is right of centre](../images/decisions/DR-0033-hourly-before.png) | ![The number is centred](../images/decisions/DR-0033-hourly-after.png) |

The target screens move in the same way while a digit is edited, and while Save or Cancel is highlighted.

## Why this option

The screen looks the same for every total, and the two labels match. The values keep their size, and 11 pixels stay free
with five digits. For the target screens, it is the fix that the issue suggests.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | The text stays cut off, and the target off centre |
| Draw the total in the 8 x 13 bold font from 10,000 ml (picture below) | Changes the screen only when the text does not fit | The total changes size at 10,000 ml, and only 1 pixel stays free |
| Always use the 8 x 13 font for both values | One font for every value | Makes the values on the default screen smaller for everyone |
| Remove the gap before the label | Smallest change | The number and label would touch, or nearly |

The narrower total:

![A narrower total, with the label on one line](../images/decisions/DR-0033-total-narrower.png)

## Consequences

- `monitoring_screen_1.rs` and `set_number.rs` in `smartcoaster-core` change.
- Reference images change: the 8 images of monitoring screen 1, the 22 images of the daily and hourly target screens, and
  the 4 images of the simulated day, which show monitoring screen 1.
- The UI specification changes as shown below.
- Stored data, the update protocol, the host tools and dependencies do not change.

## Benefits

- All the text on monitoring screen 1 can be read, up to the largest daily target and beyond, to 99,999 ml.
- The number on the target screens lines up with the title.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Users notice that the default screen has changed | Certain, minor | The words, values and fonts are the same. Only the label's layout and word order change |
| `today` over `ml` reads less well than `ml today` | Possible, minor | It has the same form as `average` over `ml/hr` above it |

## Verification

Both bugs already have a test in `smartcoaster-core/tests/screen_bugs.rs`, marked as an expected failure. The marks are
removed first, and the tests are seen to fail. They then pass with the fix.

- `the_largest_total_fits_monitoring_layout_1` (DSP-03): nothing is drawn outside the display with a total of 10,000 ml.
  It is extended to 9,999.6 ml, which is shown as `10000`, and to 99,999 ml.
- `the_target_is_centred` (TGT-02), renamed to `the_targets_are_centred`: the number and its unit are
  centred. It is extended to the hourly target.
- The reference image tests for the monitoring screens, the settings screens and the simulated day are seen to fail with the new code. The images are then
  updated and looked at. No other image may change.

## Changes to grounding documents

None in the requirements, architecture or verification plan.

In the UI specification:

- Section 5.2, table of labels: `ml today` becomes `today ml`.
- Sections 5.1 and 5.2, the two pictures of monitoring screen 1: the label is on two lines, as shown above.
- Section 7.1, the four pictures of the target screens: the number and its unit move 8 pixels left, as shown above.
