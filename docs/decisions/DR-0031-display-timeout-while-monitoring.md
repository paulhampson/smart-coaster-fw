# DR-0031: Let the display time out while monitoring

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | DSP-10. It stays Partial, for a different reason |
| **Related** | Fixes [#8](https://github.com/paulhampson/smart-coaster-fw/issues/8). Not fixed here: [#18](https://github.com/paulhampson/smart-coaster-fw/issues/18). Follows [DR-0027](DR-0027-display-timeout-value-and-default.md) |

## Context

The display should go blank after the chosen period without activity. On the monitoring screen, where the coaster spends
nearly all of its time, it never does.

The drink monitor sends new figures at least once a minute, even when nothing has happened. The display counts each of
them as activity. The shortest timeout is 5 minutes, so it is never reached.

This was found by reading the code, and has been reproduced on a computer. It has not been tried on a coaster.

## Decision

New figures no longer count as activity. On the monitoring screen, only these do:

- a button press or a turn, as now
- a vessel being placed or lifted
- the scale failing while monitoring, so that the message is seen

```mermaid
flowchart LR
    a["Button or encoder"] --> on
    b["Vessel placed or lifted"] --> on
    c["Scale fails"] --> on
    d["New figures,<br/>every minute"] --> fig["Kept for when<br/>the display is on"]
    on["Turn the display on,<br/>and start the timeout again"]
```

Figures that arrive while the display is blank are still stored, so the screen is up to date when it comes back on.

Only `smartcoaster-core/src/hmi/display.rs` changes. A change of screen or of brightness still counts as activity.

## User interface

No screen looks different. What changes is **when the monitoring screen goes blank**. For example, with a timeout of 5
minutes, and a vessel placed at the start and lifted after 20 minutes:

| | 4 minutes | 6 to 20 minutes | Vessel lifted |
|---|---|---|---|
| **Now** | ![Monitoring screen](../images/decisions/DR-0031-on.png) | ![Monitoring screen](../images/decisions/DR-0031-on.png) | ![Monitoring screen, no vessel](../images/decisions/DR-0031-lifted.png) |
| **After** | ![Monitoring screen](../images/decisions/DR-0031-on.png) | ![Blank](../images/decisions/DR-0031-blank.png) | ![Monitoring screen, no vessel](../images/decisions/DR-0031-lifted.png) |

The monitoring pictures are reference images from the real screen code, enlarged. The blank one is drawn.

The LEDs do not change. They keep showing progress while the display is blank.

## Why this option

- The display comes on when the user takes a drink, which is when they are likely to look at it.
- It goes blank when nobody is using the coaster, as DSP-10 asks.
- It is the fix that the issue suggests, and a small change.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | The figures can always be seen | The timeout setting does nothing on the main screen, and the display wears |
| Count only the button and encoder | Closest to the wording of DSP-10 | The display would stay blank during a drink. The user would have to press the button, which opens the settings (#18) |
| Count figures only if they have changed | Shows new figures as they come | The rates change nearly every minute, so the display would still never go blank |
| Send figures less often | Fewer messages | The figures would be out of date, and the bug would return with a longer timeout |
| Fix #18 in the same change, so that the first input only wakes the display | A press on a blank screen would not open the settings | It changes behaviour on every screen and has its own issue. It can follow separately |

## Consequences

- With the default timeout, the monitoring screen goes blank 30 minutes after the last activity. Users will notice this
  after the update. The longest timeout is 60 minutes, and there is no choice for "always on".
- Stored data, the update protocol, the host tools and dependencies do not change.
- The fix for [#7](https://github.com/paulhampson/smart-coaster-fw/issues/7), in
  [pull request 79](https://github.com/paulhampson/smart-coaster-fw/pull/79), changes the same lines and the same
  sentence of the UI specification. Its rule is kept: a vessel counts only while the monitoring screen is shown.

## Benefits

- The timeout setting works on the screen that is shown most.
- Less wear on the display, which is an OLED and can burn in.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Some users prefer a display that is always on | Possible, minor | They can choose 60 minutes. An "always on" choice would be a new requirement |
| A press or turn on the blank monitoring screen opens the settings or changes the layout (#18). Until now this could hardly happen there | Likely, minor | Lifting the vessel wakes the display without this effect. #18 remains open |
| A wrong weight reading turns the display on | Unlikely, minor. It needs a stable change of more than 10 g | None. It goes blank again after the timeout |

## Verification

These are written first. They fail today, and pass with a trial version. All tests on the simulated coaster also pass with
it, including the soak test.

| Test | Requirement |
|---|---|
| New component test of the display manager. Every kind of figure arrives each minute, and the display still goes blank on time and stays blank. A vessel being placed or lifted, and a scale failure, each turn it on again | DSP-10 |
| New SIM-SET test. The whole application is left on the monitoring screen with a vessel and without one. The display goes blank after 5 minutes, stays blank for 10 more, and comes on when the vessel moves and when the encoder turns | DSP-10 |

The existing tests of the timeout in the settings stay as they are.

**On a coaster:** if the bench allows it, the finished firmware will be watched there for longer than the timeout. The
pull request will say what was seen, and what was not tried. HT-14 will cover it later.

## Changes to grounding documents

Applied after approval. The architecture does not change.

**Requirements.** The fault in #8 goes. DSP-10 is still not fully met, because the UI specification has two exceptions.

```diff
-| DSP-10 | The display shall turn off after a settable period of inactivity and turn on again on user input. | Partial | It does not turn off while monitoring. See [#8](https://github.com/paulhampson/smart-coaster-fw/issues/8). |
+| DSP-10 | The display shall turn off after a settable period of inactivity and turn on again on user input. | Partial | Input does not turn it on again during calibration or on a full-screen error. |
```

**UI specification**, section 2.3:

```diff
-- Button and encoder input, a change of screen, a brightness change and new monitoring data all count as activity.
-- Any input turns the display back on. **That input is also carried out**, so a press on a blank monitoring screen
-  opens the settings menu.
+- Button and encoder input, a change of screen and a brightness change count as activity. On the monitoring screen, so
+  do a vessel being placed or lifted, and the scale failing. New figures do not.
+- Any activity turns the display back on. **Input is also carried out**, so a press on a blank monitoring screen opens
+  the settings menu.
```

**Verification plan**, section 7.1:

```diff
-| HT-14 | Display timeout | With a 5-minute timeout the screen blanks at 5 minutes ± 5 s and wakes on input |
+| HT-14 | Display timeout | With a 5-minute timeout the monitoring screen blanks at 5 minutes ± 5 s, and wakes on input and when a vessel is lifted |
```
