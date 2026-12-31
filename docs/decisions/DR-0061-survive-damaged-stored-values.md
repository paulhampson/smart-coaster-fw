# DR-0061: Use the default for an unknown target type, and leave out damaged log entries

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | TGT-01, MON-07, MON-08 and NVM-02, whose statuses do not change |
| **Related** | Fixes [#33](https://github.com/paulhampson/smart-coaster-fw/issues/33), [#42](https://github.com/paulhampson/smart-coaster-fw/issues/42) and [#43](https://github.com/paulhampson/smart-coaster-fw/issues/43). Follows [DR-0041](DR-0041-default-for-a-timeout-that-is-not-an-option.md), which does the same for the display timeout, and [DR-0046](DR-0046-restore-the-whole-days-total.md) |

## Context

Some values in flash can stop the coaster when it reads them. It then stops again at every start, because the value is
still there.

| Issue | What is in flash | What happens now |
|---|---|---|
| #33 | A number with fewer than 4 bytes | Panic, instead of an error |
| #42 | A target type other than 0 (daily) or 1 (hourly) | Panic when the drink monitor starts, when the setting changes and when the target screen opens. The menu shows Hourly |
| #43 | A log entry of today that cannot be decoded | Panic when the drink monitor starts, and when it works out the last hour |

No way to reach any of these in normal use is known, because stored items have a CRC. The likeliest is #42: a later
version adds a target type, the user chooses it, and then goes back to this version.

All three have been reproduced on a computer, not on a coaster.

Issue #43 has a second part: an entry with an invalid time made the drink monitor wait for ever. DR-0046 has already
fixed that, but no test covers it with the drink monitor running.

While looking into #43, one more case was found. An entry can be decoded, but hold a total or drink that is not a finite
number (NaN or infinity). That does not stop the coaster, but can spoil the last-hour figure, and today's total until
midnight.

## Decision

Nothing that is read from flash through these three paths can stop the coaster.

```mermaid
flowchart LR
    a["Target type"] --> b{"Known?"}
    b -- yes --> c["Use it"]
    b -- no --> d["Use daily,<br/>and log a warning"]
    e["Log entry"] --> f{"Can it be decoded, with<br/>a finite total and drink?"}
    f -- yes --> g["Count it"]
    f -- no --> h["Leave it out,<br/>and log a warning"]
```

- **Numbers (#33):** `StoredDataValue::deserialize_from` checks the length itself, and gives `BufferTooSmall`.
- **Target type (#42):** one new function, `MonitoringTargetPeriodOptions::from_setting`, turns the stored setting into
  a target type. The drink monitor, the target screen and the menu all use it, so they always agree.
- **The stored target type is not changed.** It is replaced when the user next chooses one. A user who goes back to the
  later version finds their choice again.
- **Log entries (#43):** the drink monitor leaves out an entry that cannot be decoded and carries on with the next. An
  entry whose total or drink is not a finite number counts as one that cannot be decoded.

## User interface

No screen has a new design. These differ only when the stored target type is not known. The pictures come from the real
screen code, enlarged, the ones after with a trial version of this change.

| Screen | Now | After |
|---|---|---|
| Drink Monitoring menu | ![Target type, Hourly](../images/decisions/DR-0061-menu-before.png) | ![Target type, Daily](../images/decisions/DR-0061-menu-after.png) |
| Target | The coaster stops | ![Daily target](../images/decisions/DR-0061-target-after.png) |
| Monitoring, and the LEDs | The coaster stops | As for a daily target |

With a damaged log entry, the coaster now stops. After the change, monitoring looks as it always does, without that
entry's drink in the last hour. Its drink is usually still in today's total, because later entries hold the total too.

The web page and the command-line tool do not change.

## Why this option

- The coaster keeps working, and the user can correct the target type in the menu.
- A missing target type already gives daily. An unknown one now gives the same, as #42 asks.
- One damaged entry costs at most one drink, not the whole history.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work. It is not known to happen | The coaster stops at every start, and the user cannot repair it |
| Replace the `unwrap` calls only, and leave the menu | Smaller change | The menu would show Hourly while the target is daily |
| Store daily in place of an unknown type | The flash is clean again | Loses the user's choice if they return to the later version, and writes to flash without being asked |
| Stop reading the log at a damaged entry | Simple | Loses all later drinks of the day |
| Tell the user on the screen about a damaged entry | The user knows that a figure may be low | A new message for something that is not known to happen, and that the user cannot act on |

## Consequences

- Code changes in `smartcoaster-core` only: the stored values, the drink monitor, the target screen and the menu.
- The stored format does not change, so settings and history on existing coasters stay as they are.
- Dependencies, the bootloader, the update protocol and the host tools do not change.

## Benefits

- A damaged or unknown value no longer makes the coaster unusable.
- The menu shows the target type that is really used.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Damage goes unnoticed, because the coaster no longer stops | Unlikely, minor | A warning is logged for each entry left out and each unknown target type |
| A damaged entry that still decodes to a finite, but wrong, number is counted | Very unlikely, because of the CRC. The total could be wrong until midnight | Accepted. It cannot be told from a real drink with certainty |
| A target type added later without being added to `from_setting` would quietly be daily | Unlikely, minor | `target_types_convert_to_stored_value_and_back` checks each option |

## Verification

These were written first and tried. Those for the faults above fail today for the expected reason. All pass with a trial
version of this change, as do all other tests of `smartcoaster-core`.

| Test | Requirement |
|---|---|
| UT-SET, existing: a cut-short value of any type is an error. The two tests marked as expected failures for #33 become part of `short_data_is_an_error` | NVM-02 |
| UT-LOG, existing: `target_mode_damaged_into_a_number_is_an_error` loses its mark for #33. The two tests that skipped this case no longer do | NVM-02 |
| UT-LOG, new: a total or drink that is not a finite number, or not of the right type, is an error | NVM-02, MON-08 |
| UT-SET, new: a missing or unknown target type is daily | TGT-01 |
| UT-SET, existing: `unknown_target_type_is_daily` loses its mark for #42. It also checks a change of the setting to an unknown type | TGT-01 |
| UI-SET, new: with an unknown type, the menu and the target screen are the same as with daily | TGT-01 |
| CT-MON, new: with damaged entries before, between and after good ones, the total and last hour are those of the good ones, and new drinks count. The damage is, in turn, an invalid time, an unknown type, a wrong type, a drink that is NaN, and every byte. The case of the invalid time passes today | MON-07, MON-08, NVM-02 |

**Not tested:** a real coaster. Putting damaged values into its flash would need new test commands, and the code is the
same as on a computer.

## Changes to grounding documents

In section 6.2 of the architecture:

```diff
-| 5 | `MonitoringTargetType` | u8 | Drink monitor | 0, daily |
+| 5 | `MonitoringTargetType` | u8 | Drink monitor | 0, daily. Also used for a number that is not known |
```

In section 6.3 of the architecture, after "Reading back uses only the timestamp, the total and the last field.":

```diff
+An entry that cannot be decoded, or whose total or consumption is not a finite number, is left out.
```

In section 3 of the verification plan, in the row for CT-MON:

```diff
-totals and last-hour figure restored after a restart;
+totals and last-hour figure restored after a restart, also with damaged entries in the log;
```
