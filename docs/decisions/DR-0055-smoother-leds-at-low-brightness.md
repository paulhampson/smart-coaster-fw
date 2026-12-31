# DR-0055: Give the LEDs finer light steps, and light more of them in rotating patterns

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31, with the change in point 6 of the decision |
| **Requirements** | LED-03, whose text changes. LED-02 and SET-08, whose text and status do not change |
| **Related** | [#82](https://github.com/paulhampson/smart-coaster-fw/issues/82). Touches [OI-0012](../OPEN_ITEMS.md). Follows [DR-0050](DR-0050-show-scale-errors-on-the-leds.md) and [DR-0052](DR-0052-show-progress-when-monitoring-opens.md) |

## Context

Issue #82 asks for a review of the LED brightness levels and patterns, and for improvements. This review was made from
the code, by calculation. **Nobody has looked at a coaster for it.**

### Brightness levels: evenly spaced already

"Seen" is how bright the light looks, from 0 to 100 (CIE lightness). Even steps in it look even.

| Setting | Stored value | Light, of the most possible | Seen | Step from the one before |
|---|---|---|---|---|
| Low | 75 | 3% | 21 | 21 |
| Medium | 128 | 15% | 45 | 24 |
| High | 200 | 51% | 76 | 31 |
| Max | 255 | 100% | 100 | 24 |

The levels are not the problem. What is left of the colours at the low levels is.

### Patterns: too few steps, mostly at Low and Medium

Each part of an LED (red, green and blue) has 256 light steps. The code dims the colour, corrects it for the eye (gamma
2.8) and rounds down. At Low, almost no steps are left:

| Pattern at Low | Sent at its brightest (R, G, B) | Exact value | Different colours in a fade |
|---|---|---|---|
| Monitoring, green | 0, 3, 0 | 0.1, 2.6, 0.4 | 4, over 2 s |
| Monitoring, amber | 7, 4, 0 | 7.4, 4.4, 0.2 | 12 |
| Monitoring, red | 6, 0, 0 | 6.0, 0.1, 0.1 | 7 |

So the fades jump instead of gliding, colours change as they fade, and the LEDs are dark for more of the time. At
Medium, green has 14 colours. At High and Max the steps are too small to matter.

### Update rate and movement

| Finding | Effect |
|---|---|
| 30 frames a second. The red error pulse goes from dark to bright in 6 frames | Visible steps in fast patterns, at every brightness |
| After each cycle the pattern stops for a frame or two, and what was left over is lost | A small jerk each time round. The error pulse runs at 2.5 a second, although the code asks for 3 |
| The rainbow gives the first and last LED the same red, although they are neighbours | A flat spot that stays in one place on the ring |
| The monitoring colours differ in light: at any setting, green gives about a third of the light of amber | Green is the weakest in a bright room |
| In rotating patterns, only one LED in each wave is at full brightness, and only for a moment | Little light reaches the edge of the enclosure. The owner pointed this out |

## Decision

Keep the brightness levels. Work out the light in fine steps, and show parts of a step by switching quickly between two
steps.

```mermaid
flowchart LR
    a["Position,<br/>from the clock"] --> b["Pattern"] --> c["Gamma, colour<br/>and brightness,<br/>65,536 steps"] --> d["Round to a<br/>quarter step"] --> e["Dither: pick the<br/>step above or below"] --> f["LEDs,<br/>256 steps"]
```

1. **Finer light.** Position, gamma, colour and brightness are worked out with 65,536 steps, and rounded only once, at
   the end.
2. **Dithering.** To show 2¼, an LED gets 2, 2, 2, 3 in four frames, and the eye sees the average. Only quarters are
   used, so nothing repeats slower than 60 times a second. LEDs take turns, so that they do not all change together.
3. **240 frames a second** instead of 30. Dithering needs this, and it makes movement smoother.
4. **No pause after each cycle.** The error and calibration pulses are set to 2.5 a second, so they stay as fast as they
   are today. This also stays below the 3 flashes a second that accessibility guidance gives as a limit.
5. **An even rainbow.** The 12 LEDs are spread over the whole colour wheel.

6. **More LEDs at full brightness in rotating patterns.** The owner asked for this when approving. While monitoring, the
   ring has three waves of four LEDs. At least two of each four are now always at full brightness, and the others fade
   down to dark and back. Each LED is fully lit for half of the cycle, and fades for the other half. The rotating green
   of a completed calibration, with two waves of six LEDs, changes in the same way: at least three of each six.

The new sums use whole numbers only. They run 8 times as often, and the coaster's processor is slow with fractions.

If dithering turns out to flicker on a real coaster, one constant in the code turns it off. The rest still helps.

## User interface

Colours, brightness levels, directions and the menu do not change. These are calculated drawings, not photographs. The
two rotating rings and the shape of the fades after the change were drawn after approval, from the owner's request.

**Rotating pattern while monitoring:**

| Now: one LED of each four at full | After: two of each four at full |
|---|---|
| ![Green ring with three bright LEDs](../images/decisions/DR-0055-wave-now.png) | ![Green ring with six bright LEDs](../images/decisions/DR-0055-wave-after.png) |

As the pattern turns, a third LED of each four is at full for a moment. On average the ring gives about 2.4 times as
much light as now, at every brightness level. That is still less than the rainbow or steady red.

**One LED during a 4 second fade while monitoring.** Each strip is lightened by the same amount for now and after, so
that the steps can be seen. Red has the same steps, but takes 1.3 s.

At Low:

![Fades at Low, now with 3 to 11 bands, and after with many more](../images/decisions/DR-0055-fade-low.png)

At Medium:

![Fades at Medium, now with visible bands, and after nearly smooth](../images/decisions/DR-0055-fade-medium.png)

| Different colours in a fade | Low, now | Low, after | Medium, now | Medium, after |
|---|---|---|---|---|
| Green | 4 | 12 | 14 | 54 |
| Amber | 12 | 49 | 53 | 198 |
| Red | 7 | 25 | 28 | 109 |

At Low, green is still the coarsest, because it gives the least light.

**The rainbow on the About screen:**

| Now: LEDs 12 and 1 are the same | After: all differ by the same amount |
|---|---|
| ![Rainbow with two red LEDs](../images/decisions/DR-0055-rainbow-now.png) | ![Even rainbow](../images/decisions/DR-0055-rainbow-after.png) |

**Time for one cycle:**

| Pattern | Now | After |
|---|---|---|
| Monitoring, green and amber | 4.06 s | 4.00 s |
| Monitoring, red | 1.39 s | 1.33 s |
| Calibration complete | 1.06 s | 1.00 s |
| Error and calibration pulses | 0.40 s | 0.40 s |

**What is expected to be seen:** at Low and Medium, fades glide instead of jumping, and colours stay truer as they dim.
At High and Max, only the error pulse and calibration
patterns look a little smoother. Rotating patterns are clearly brighter, with a shorter dark part.

## Why this option

- It fixes the cause, which is the lack of steps. The levels are already even.
- Stored settings keep their meaning, and a user's chosen brightness looks as bright as before.
- Everything can be tuned after looking at it, by changing a few constants.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No risk | Fades step visibly at Low and Medium |
| Everything except dithering | No risk of flicker | Smoother movement, but green at Low still has only 3 or 4 steps |
| A brighter Low | More steps without dithering | It may be too bright for a dark room. Twice the light gives only twice the steps |
| A dimmer Low | Better in a dark room | Fewer steps, so fades get coarser. Can be decided after looking at a coaster |
| Move High down to about 186, for slightly more even steps | Steps of 27 and 28 instead of 31 and 24 | Hardly visible, and coasters that have stored 200 would not follow |
| Eighths of a step | Twice as many steps | Repeats only 30 times a second, which can be seen to flicker |
| 480 frames a second, with eighths | Twice as many steps, still at 60 a second | More work for the processor. Some WS2812 LEDs switch only about 430 times a second themselves, so they could not follow |
| Two of each four at full for a moment only, with longer fades | Slower, softer fades | Gives less light, and the owner asked for two instead of one |
| Brighter green | Easier to see in a bright room | Changes a colour. LED-11 covers choosing colours |
| Fade between patterns | Smoother changes of state | That is LED-12, a separate change |

## Consequences

- The pattern code in `smartcoaster-core/src/led` is mostly rewritten, with a new part for light and dithering.
  `led_manager.rs` gets the new rate and pulse speed.
- The LED task wakes 240 times a second instead of 30.
- `led get`, a test command, can give colours that differ by one step from one call to the next.
- The ring uses more current while monitoring than today, but less than with the rainbow.
- Stored data, the update protocol, the host tools and dependencies do not change.

## Benefits

- Smooth, calm fades at the levels that suit a dim room.
- Colours that stay recognisable at Low.
- More light at the edge of the enclosure while monitoring.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Rotating patterns are now too bright, above all at Low in a dark room | Possible, minor | The owner looks at a coaster before merging. The levels and the width of the bright part can be changed |
| With shorter fades, movement is harder to see | Possible, minor | As above |
| Dithering flickers. The LEDs also switch themselves on and off, at a rate that differs between WS2812 versions, and the two could beat | Possible, moderate. Most likely at Low | The owner looks at a coaster before merging. One constant turns dithering off |
| More frequent LED work delays the scale's clock line, which gives wrong readings (OI-0012). Both run in the same group of tasks | Unlikely, because each frame needs less work than today. Moderate | Measure the time for one frame, and count bad readings on the test coaster, with the firmware from before and after |
| Writing to flash stops the LEDs for a moment. A dithered LED then stays one step off | Certain, minor. LEDs stop at these times today | None |
| Slower simulated tests | A simulated day took 20 s instead of 17 s in a trial | None needed |

## Verification

New tests are written first, and seen to fail. A trial version of this change exists, but is not on the branch.

| Test | Requirement |
|---|---|
| UT, new: light is within a quarter step of the exact value for every level, and never goes down as the level goes up | SET-08 |
| CT-LED, new: averaged over four frames, each monitoring colour at Low keeps its red, green and blue parts to within a quarter step, and a fade has at least the number of colours given above | LED-02, SET-08 |
| CT-LED, new: a dithered value repeats within four frames, and black stays black | LED-02 |
| CT-LED, new: while monitoring, at least two of each four LEDs are always at full brightness, and every LED gets dark once a cycle | LED-01 |
| CT-LED, new: cycles take the times given above, with no pause | LED-01, LED-02 |

**Existing tests that must change**, because they check what this record changes:

| Test | Change |
|---|---|
| `there_are_30_frames_a_second`, and the rate in `leds_carry_on_and_brightness_changes_during_a_log_read` | 240 frames a second |
| `single_colour_wheel_turns` | More than one LED is at its brightest. It checks which ones |
| `rainbow_wheel_turns` | All 12 LEDs differ. It now checks that the first and last are the same |
| Colours and times in `led_task.rs`, `led_controller.rs` | Colours are averaged over four frames and compared with the exact value, to within a quarter step. Times are those above |
| Simulated scale faults: "every LED shows the same red" | LEDs may differ by one step |
| `leds_show_progress_after_the_settings_with_an_unsteady_weight`. Added after the review | It compares light added up over four frames, because the LEDs of a steady colour now differ in a single frame |

### On a coaster, without a person

The frame rate and the scale readings, before and after, on the test coaster on 2026-12-31 with test images:

| | Before | After |
|---|---|---|
| Time since the LED task last ran, 600 samples | 0 to 32 ms | 0 to 4 ms, which fits 240 frames a second |
| Purple at Low (exact 3.69, 0.17, 3.69), average | 4.00, 0.00, 4.00 | 3.75, 0.24, 3.76, from neighbouring steps only |
| Changes of the raw weight in 240 s, coaster untouched | 811 | 811 |
| False readings among them | 1, of -1 | 0 |
| Others more than 200 steps from the median | 0 | 0 |
| Highest stack use seen in the two runs | 13.3 KB of 228 KB | 13.4 KB of 228 KB |

So there is no sign that the scale gets worse. One run is too short to say whether false readings are now rarer or more
frequent, because there is only about one in 800. The time for one frame was not measured by itself.

### To be looked at by the owner before merging

**Untested until then:** smoothness, flicker, colours, and whether the levels suit dim and bright rooms.

1. From the checks of the pull request, download `smartcoaster-application`, and install the `.bin` file from it in
   update mode, with the web page or the command-line tool. Settings and history are kept.
2. Under Drink Monitoring, set the target type to Hourly, then set the target. With nothing drunk
   in the last hour, 0 ml gives green, 100 ml amber and 500 ml red.
3. In a dim room, look at each colour at Low and then Medium. Are the fades smooth? Is there any flicker, also when you
   look past the coaster or move your eyes quickly? Does green look green?
4. In the settings, look at the steady purple at each level. Do Low, Medium, High and Max look evenly spaced?
5. In a bright room, look at monitoring at High and Max. Is it bright enough, also at the edge of the enclosure? Is the
   movement still clear?
6. Open About. Does the rainbow turn evenly, with no flat spot?
7. To compare, choose **Load Latest Release** on the web page and install it. Look at step 3 again.

The answers will be recorded here. The levels, the frame rate, dithering and the width of the bright part
can each be adjusted.

## Changes to grounding documents

Applied after approval.

**Requirements**, section 6:

```diff
-| LED-03 | LED animations shall update 30 times per second. | Implemented | `led_manager.rs` |
+| LED-03 | LED animations shall update 240 times per second. | Implemented | `led_manager.rs` |
```

**Architecture**, section 7.8, after the table:

```diff
+Patterns are drawn 240 times a second. Light is worked out in 65,536 steps, with whole numbers only, because the task
+shares its priority with the scale. The LEDs have only 256 steps, so quarters of a step are shown by dithering: an LED
+switches between two neighbouring steps, in a pattern of at most four frames
+([DR-0055](decisions/DR-0055-smoother-leds-at-low-brightness.md)).
```

**Verification plan**, sections 3.3 and 7.1:

```diff
-| CT-LED | LED manager and controller | [...]; brightness; 30 frames per second |
+| CT-LED | LED manager and controller | [...]; brightness; smooth fades at low brightness; 240 frames per second |
```

```diff
-| HT-15 | LEDs | The colours sent match the state and thresholds; 30 ± 3 updates per second, including during a 60-second log read |
+| HT-15 | LEDs | The colours sent match the state and thresholds, to within one step; 240 ± 24 updates per second, including during a 60-second log read |
```

**UI specification**, section 8. "Turns" is also corrected, because the pattern takes several cycles to go round the
ring:

```diff
-| Monitoring, no more than 50 ml/hour behind target | Green (50, 168, 82) | Rotating, 0.25 turns/s |
-| Monitoring, more than 50 and up to 200 behind | Amber (245, 203, 66) | Rotating, 0.25 turns/s |
-| Monitoring, more than 200 behind | Red (227, 54, 54) | Rotating, 0.75 turns/s |
+| Monitoring, no more than 50 ml/hour behind target | Green (50, 168, 82) | Rotating, repeats every 4 s |
+| Monitoring, more than 50 and up to 200 behind | Amber (245, 203, 66) | Rotating, repeats every 4 s |
+| Monitoring, more than 200 behind | Red (227, 54, 54) | Rotating, repeats every 1.3 s |
```

```diff
-| Calibration: complete | Green (0, 255, 0) | Rotating, 1 turn/s |
+| Calibration: complete | Green (0, 255, 0) | Rotating, repeats every 1 s |
```

```diff
-- **Rotating** patterns fade from bright to dark round the ring: three times while monitoring, and twice for
-  calibration.
+- **Rotating** patterns have waves of light round the ring: three while monitoring, and two for calibration. Half of each
+  wave is at full brightness, and the other half fades to dark and back.
+- **Smooth fades:** the LEDs are updated 240 times a second. At low brightness, an LED switches quickly between two
+  neighbouring steps, to show light between them.
```
