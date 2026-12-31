# DR-0038: Refuse bad calibration measurements and early button presses

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-31 |
| **Approved by** | *Name and date, once approved* |
| **Requirements** | WGH-02 and WGH-03, which become Implemented. WGH-04. WGH-05, which stays Partial |
| **Related** | Fixes [#40](https://github.com/paulhampson/smart-coaster-fw/issues/40), [#41](https://github.com/paulhampson/smart-coaster-fw/issues/41) and [#55](https://github.com/paulhampson/smart-coaster-fw/issues/55). Not fixed here: [#57](https://github.com/paulhampson/smart-coaster-fw/issues/57), [#60](https://github.com/paulhampson/smart-coaster-fw/issues/60) |

## Context

Calibration measures the noise, then the empty coaster, then a 500 g mass. It stores three values: how many noisy bits to
discard, the tare, and the gradient (grams for each step of the reading). The last two are counted in steps of the
lowest bit that is kept, so **the three are only right together**.

| Fault | Effect |
|---|---|
| A press during "Please wait" is kept, and answers "Put 500g on device" (#55) | The mass is never placed |
| Calibration with no mass is reported as done (#40) | An infinite gradient, or a very large one, is stored. Weights are wrong until the next calibration |
| Almost no noise gives a number below zero, which wraps round to 192 or 253 to 255 (#41) | For 253 to 255, no weight can be measured |
| The number of bits to discard never goes down | Calibrating again does not repair it |
| Each value is stored as soon as it is measured | If calibration fails, or the power is cut during it, new values are mixed with old ones |

The last two are wider than the issues say. If the coaster is **bumped once while the noise is measured**, one odd reading
is enough to store 20 bits. After that every calibration gives an infinite gradient, with no way back. This was
reproduced on a computer.

### What a real scale gives

The scale of the test coaster was read for 3 minutes on 2026-12-31, with firmware from `main` and nothing changed but the
log level. The gradient is the one stored on it. No known mass was placed.

| | |
|---|---|
| Stored calibration | Tare -3090.45, gradient **-0.61 g** for each step, 7 bits discarded |
| Change for 500 g | About 820 steps, downwards |
| Noise and drift | Readings stayed within 5 steps |
| False readings | **One in 785 was -1**, about 3100 steps from the others. The cause is not known ([OI-0012](../OPEN_ITEMS.md) has a possible one) |

One such reading among the 20 of a measurement moves the average by about 155 steps. That could pass for a mass. While
the noise is measured, it would store about 16 bits.

## Decision

1. **Ignore early presses.** Input that arrived before a prompt is discarded when the prompt is shown.
2. **Store all three values together, at the end.** Until the mass has been measured and accepted, the coaster keeps using
   and storing the old calibration.
3. **Refuse a mass that is not detected.** The 500 g must change the reading by at least 100 steps, which is 5 g for each
   step. Otherwise calibration fails and the old calibration is kept.
4. **Leave out false readings.** Each measurement still takes 20 readings. Those further from the middle one than 8 times
   the usual distance, and than 8 steps, are not used.
5. **Limit the bits to discard** to between 0 and 23, and let a new calibration lower the number.
6. **Check the stored values at start-up,** as set out below.

```mermaid
flowchart TD
    noise["Measure the noise"] --> tare["Measure the empty coaster"] --> prompt["Ask for 500 g.<br/>Discard earlier input"]
    prompt -- "press" --> mass["Measure the mass"] --> check{"Changed by at<br/>least 100 steps?"}
    check -- yes --> store["Use and store the bits,<br/>tare and gradient"]
    check -- no --> keep["Show the error.<br/>Keep the old calibration"]
```

The limit of 5 g comes from the drink monitor, which looks for changes of 10 g. The test coaster is 8 times better than
that, and its noise and drift are 20 times below it. The reading may go up or down, because that depends on how the load
cell is connected. On the test coaster it goes down.

### Wrong values already on coasters

Nothing is written at start-up. The stored format does not change, so older firmware can still read it.

| Stored on the coaster | After the update |
|---|---|
| A good calibration | Used as it is. No need to calibrate again |
| 192 bits | Read as 0 bits. Today's firmware already does this by accident, because a shift uses only the lowest 5 bits of the number. **Such a coaster may weigh correctly, and still will** |
| 24 to 31 or 253 to 255 bits | "Not calibrated": the weight reads 0 g until the next calibration |
| A tare or gradient that is infinite or not a number, or a gradient over 5 g for each step | The same |
| 0 bits | Accepted as measured. Today the noise is measured again at each start, which could make the tare and gradient wrong |

A wrong calibration that looks normal, such as one made with a lighter object, cannot be told from a good one and is used
as it is.

Calibrating puts all of them right. The user is not told that calibration is needed, as on a new coaster today.

## User interface

No screen has a new design. What changes is which one is shown. The pictures are from the real screen code.

**Pressing the button with no mass on the coaster:**

| Prompt | Now | After |
|---|---|---|
| ![Put 500g on device](../images/decisions/DR-0038-add-mass.png) | ![Calibration complete](../images/decisions/DR-0038-complete.png) | ![Scale calibration failed](../images/decisions/DR-0038-failed.png) |
| LEDs pulse violet | LEDs rotate green, then the settings open | LEDs pulse red. The coaster must be restarted, as after any calibration error |

**Pressing the button during "Please wait":**

| Press here | Now, without another press | After |
|---|---|---|
| ![Please wait](../images/decisions/DR-0038-wait.png) | ![Calibration complete](../images/decisions/DR-0038-complete.png) | ![Put 500g on device](../images/decisions/DR-0038-add-mass.png) |
| | | It waits for a new press |

## Why this option

- A failed or abandoned calibration cannot harm one that worked. Switching off is the only way to cancel today (WGH-08).
- One rule, "can this calibration tell 5 g?", covers no mass, a bumped scale and bad stored values.
- The user sees an existing error message, as WGH-05 asks.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | A missed step breaks weighing, sometimes for good |
| Make only the changes the issues suggest | Smaller | A bumped scale could still never be repaired. A failed calibration would still replace the tare, and could change the bits under the old gradient |
| Refuse only a change of exactly zero | Simplest | Noise nearly always gives a small change, so it would hardly ever work on a coaster |
| Check only the size of the change, and not for false readings | Less code | One false reading could pass for a mass, or store a wrong number of bits |
| Use the middle reading in place of the average | Also ignores false readings | It is a whole step, 0.6 g on the test coaster. An average is finer |
| Set the limit from the old gradient | Could also find a wrong mass | There is no old gradient on a new coaster, and the old one may be the one that is wrong |
| After a missing mass, go back to the settings or ask again, with no restart | Kinder to the user | It needs a new screen or message. The error screens need a restart until WGH-06 is built, and this can be part of it |
| Treat 192 as "not calibrated" | One rule for all wrong values | It would remove a calibration that works |
| Correct the stored values at start-up | The stored values would look right | A flash write with no benefit, because they are checked at each start anyway |

## Consequences

- False readings outside calibration are not changed. One still shows as a wrong weight for a quarter of a second. OI-0012
  asks whether that matters, and will gain what was measured here.
- `weight.rs` and `application_manager.rs` in `smartcoaster-core` change.
- A coaster that shows wrong or meaningless weights because of a bad calibration shows 0 g instead.
- While calibration runs, weights still use the old calibration.
- The update protocol, the host tools and dependencies do not change.

## Benefits

- Calibrating again always repairs a bad calibration.
- Skipping a step no longer breaks the scale without a message.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A light object, or a hand on the coaster, is taken for the 500 g | Possible, serious. It happens today too | None. The firmware cannot tell a wrong mass. Calibrating again repairs it |
| The mass is on the coaster in step 1 and removed in step 3, so weights come out negative | Unlikely, serious. It happens today too | None. A load cell connected the other way looks the same, and the test coaster has one |
| Ten or more false readings in one measurement | Very unlikely. One was seen in 785 | Calibrating again repairs it |
| A working coaster has steps of more than 5 g, and reads 0 g after the update | Very unlikely. It could hardly detect drinks | It can be calibrated again |
| The noise is a little higher at one calibration than the next, and the number of bits goes up and down | Likely, harmless | The tare and gradient are measured with the same number of bits |
| The power is cut in the moment when the three values are written | Very unlikely, serious | The time at risk falls from the whole calibration to three flash writes |

## Verification

These were tried first. All pass with a trial version, and so do all the other tests of the application on a computer.
All but the one with very large noise fail on today's code. That one guards the upper limit.

| Test | Requirement |
|---|---|
| UT-WGH, existing: no mass, and no noise. They lose their expected-failure marks, and get more cases: changes just under and over the limit, in both directions, and one reading that differs | WGH-05, WGH-03 |
| UT-WGH, new: very large noise; 0 bits kept after a restart; the old calibration used and stored until the new one is complete, and after it fails | WGH-03, WGH-04, WGH-05 |
| UT-WGH, new: each kind of wrong stored value in the table above, then a calibration that repairs it | WGH-04 |
| UT-WGH, new: readings like those of the test coaster, with one to three false ones, with the mass and without it | WGH-02, WGH-05 |
| CT-APP, existing: a press during "Please wait". It loses its expected-failure mark, and then checks that a new press works | WGH-02 |
| SIM-CAL, new: through the screens, a press during "Please wait", then no mass. The error is shown, and after a restart the coaster still weighs correctly | WGH-02, WGH-04, WGH-05 |

**One test is replaced,** because it checks the rule that this record removes. `bits_to_discard_never_go_down` becomes
`calibration_replaces_the_bits_to_discard`, which calibrates over stored values of 1, 5, 20, 192 and 253.

**On a coaster:** if the bench allows it, the finished firmware will run on the test coaster, with the button operated by
the debug probe. A press during "Please wait" must not move on, and calibrating with no mass must show the error and leave
the stored calibration as it was. The pull request will say what was seen. A successful calibration needs somebody to
place a 500 g mass, so it will not be tried there.

## Changes to grounding documents

Applied after approval.

**Requirements**, section 1:

```diff
-| WGH-02 | The user shall be able to calibrate the scale through on-screen steps: empty the coaster, then place a 500 g mass. | Partial | `CORE/application/application_manager.rs`. A button press during "Please wait" is taken as "the mass is in place". See [#55](https://github.com/paulhampson/smart-coaster-fw/issues/55). |
-| WGH-03 | Calibration shall measure the sensor noise and discard that many low-order bits from later readings. | Partial | `CORE/weight/weight.rs`. Readings with almost no noise give a wrong number of bits. See [#41](https://github.com/paulhampson/smart-coaster-fw/issues/41). |
+| WGH-02 | The user shall be able to calibrate the scale through on-screen steps: empty the coaster, then place a 500 g mass. | Implemented | `CORE/application/application_manager.rs` |
+| WGH-03 | Calibration shall measure the sensor noise and discard that many low-order bits from later readings. | Implemented | `CORE/weight/weight.rs` |
```

In WGH-05, the sentences about #40 go:

```diff
-Partial | Calibrating with no mass on the coaster is reported as done. See [#40](https://github.com/paulhampson/smart-coaster-fw/issues/40). A scale that stops answering is not reported.
+Partial | A scale that stops answering is not reported.
```

**Architecture**, section 6.2:

```diff
-| 1 | `WeighingSystemCalibrationGradient` | Float | Scale | 0, so every weight reads as 0 until calibrated |
+| 1 | `WeighingSystemCalibrationGradient` | Float | Scale | 0, so every weight reads as 0 until calibrated. The same if the calibration cannot be used (section 7.4) |
```

**Architecture**, section 7.4, in the calibration diagram:

```diff
-    WS->>SS: Save bits to discard
     WM-->>PX: RequestCompleted
     AM->>PX: tare()
     PX->>WM: WeightRequest Tare
     WM->>WS: Average 20 readings
-    WS->>SS: Save tare offset
     WM-->>PX: RequestCompleted
-    Note over AM: Display asks for the 500 g mass
+    Note over AM: Display asks for the 500 g mass. Earlier input is discarded
     U->>AM: Button
     AM->>PX: calibrate(500)
     PX->>WM: WeightRequest CalibrationAtMass
     WM->>WS: Average 20 readings
-    WS->>SS: Save gradient
+    WS->>SS: Save bits to discard, tare offset and gradient
```

**Architecture**, section 7.4, new points at the start of the list below that diagram:

```diff
+- The tare offset and gradient are counted in steps of the lowest bit that is kept, so the three calibration values are
+  only right together. A new calibration is used and saved only when all of it has been measured. On a scale that is not
+  calibrated, the bits to discard are saved as soon as they are measured.
+- A calibration with more than 5 g for each step cannot be used, because the drink monitor looks for changes of 10 g. This
+  is how a missing mass is found. The request then fails, and the old calibration is kept.
+- Each of the three measurements leaves out readings that are far from the others. The scale gives a false one now and then.
+- The saved values are checked at start-up. If they cannot be used, the scale counts as not calibrated. Firmware before
+  [DR-0038](decisions/DR-0038-refuse-bad-calibration-measurements.md) could save numbers of bits such as 192. Only the
+  lowest 5 bits of the number count, as they did in that firmware.
```

**Open items**, OI-0012:

```diff
-Check on a coaster whether this happens, and whether it is ever taken as a vessel being moved.
+Check on a coaster whether this happens, and whether it is ever taken as a vessel being moved. On 2026-12-31, one reading in 785 on the test coaster was -1. Its cause is not known. Calibration leaves such readings out ([DR-0038](decisions/DR-0038-refuse-bad-calibration-measurements.md)).
```

**UI specification**, section 7.4:

```diff
-The encoder has no effect, and there is no way to cancel. If the scale fails, the error screen (7.7) appears.
+The encoder has no effect, and there is no way to cancel. A press during step 2 is ignored. If the scale fails, or the
+500 g mass is not detected, the error screen (7.7) appears and the old calibration is kept.
```

**UI specification**, section 7.7:

```diff
-| `Scale calibration failed` | The scale failed during calibration |
+| `Scale calibration failed` | The scale failed during calibration, or the 500 g mass was not detected |
```

**Verification plan**, sections 3.2 and 3.5:

```diff
-| UT-WGH | Weight conversion and calibration | Counts to grams; noise bits discarded; negative loads; sign extension at 24 bits; calibration with no mass placed |
+| UT-WGH | Weight conversion and calibration | Counts to grams; noise bits discarded; no noise and very large noise; false readings; negative loads; sign extension at 24 bits; calibration with no mass placed; a calibration that is not completed; stored values that cannot be used |
-| SIM-CAL | Calibrate through the screens, then check a known mass |
+| SIM-CAL | Calibrate through the screens, then check a known mass; leave out the mass, and press the button too early |
```

**Verification plan**, section 9, because more test groups now check WGH-04 and WGH-05:

```diff
-| WGH-04 | CT-STO, SIM-CAL | HT-03 |
-| WGH-05 | CT-WGH, CT-MON, CT-APP, SIM-ERR | HT-16 |
+| WGH-04 | UT-WGH, CT-STO, SIM-CAL | HT-03 |
+| WGH-05 | UT-WGH, CT-WGH, CT-MON, CT-APP, SIM-CAL, SIM-ERR | HT-16 |
```
