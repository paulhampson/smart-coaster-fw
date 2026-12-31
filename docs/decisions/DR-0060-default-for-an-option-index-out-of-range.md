# DR-0060: Return the default for a display timeout option index that is out of range

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-31 |
| **Approved by** | *Name and date, once approved* |
| **Requirements** | SET-07, whose status does not change |
| **Related** | Fixes [#69](https://github.com/paulhampson/smart-coaster-fw/issues/69). Follows [DR-0041](DR-0041-default-for-a-timeout-that-is-not-an-option.md), which does the same for a stored number of minutes |

## Context

`DisplayTimeoutOptions::option_index_to_minutes` turns the position of a menu option into minutes. It is meant to return
the default of 30 minutes for a position that is not in the list.

Its range check is `index > OPTION_LIST.len()`, which is wrong by one. The list has 5 entries, at positions 0 to 4.
Position 5 passes the check, and the read past the end of the list panics. Position 6 and above give the default.

No way to reach this in normal use is known. The menu passes the position of one of its own options, and
`minutes_to_use` passes a position that it has just found in the list.

The fault has been reproduced on a computer: `index out of bounds: the len is 5 but the index is 5`.

## Decision

Read the list with `get`, and use `DisplayTimeoutOptions::DEFAULT` if there is nothing at that position:

```rust
let minutes = Self::OPTION_LIST.get(index).copied();
minutes.unwrap_or(Self::DEFAULT)
```

## User interface

None. The five options work as before, and no other position is reachable from the menu.

## Why this option

- There is no separate range check that could be wrong.
- It matches `minutes_to_option_index`, which already uses the default for a number that is not an option.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work. It is not known to happen | The function does not do what it is meant to, and a later caller could make the coaster panic |
| Change `>` to `>=` | Smallest change. The issue suggests it | It works just as well, but keeps a hand-written check beside a read that can panic |
| Return an `Option`, and let the caller decide | The caller sees the error | Every caller would use the default anyway |

## Consequences

- One function in `display_options.rs` in `smartcoaster-core` changes, and one test is added.
- Stored data, dependencies, the update protocol and the host tools do not change.

## Benefits

- No position can make this function panic.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A menu option added without its number of minutes would quietly give 30 minutes, instead of a panic | Unlikely, minor | `display_timeout_options` compares the full list of texts with the minutes, so it would fail |

## Verification

| Test | Requirement |
|---|---|
| `an_index_that_is_not_a_timeout_option_gives_the_default` (UT-SET), new. Positions 5, 6 and the largest possible give 30 minutes. It fails today at position 5, and passes with a trial version of this change | SET-07 |

The existing test `display_timeout_options` checks that the five options still work.

**Not tested:** a real coaster. Its menu cannot pass such a position.

## Changes to grounding documents

None.
