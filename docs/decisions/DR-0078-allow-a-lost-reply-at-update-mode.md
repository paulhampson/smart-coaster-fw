# DR-0078: Allow a lost reply to the click that starts update mode

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2027-01-02 |
| **Approved by** | Paul Hampson, 2027-01-02 |
| **Requirements** | BOOT-09, NVM-01 and SET-04, which the two tests check. No status changes |
| **Related** | Fixes [#157](https://github.com/paulhampson/smart-coaster-fw/issues/157). The newer test came with [DR-0073](DR-0073-always-read-drink-monitor-messages.md). No new dependencies |

## Context

`no_input_is_lost_just_after_the_first_start` in `smartcoaster-sim/tests/update_mode.rs` fails at random. CI can then fail
for a pull request that has nothing to do with it.

The last click of the test starts update mode, and the simulated coaster restarts at once. It sends its reply to
`btn click` just before, but the connection can close before the test has read it. The test takes that for a failure.

```mermaid
sequenceDiagram
    participant T as Test
    participant C as Simulated coaster
    T->>C: btn click
    Note over C: Starts update mode
    C-->>T: Reply, lost if the connection closes first
    Note over C: Saves its state, closes the connection, restarts
    T->>C: sim advance 1
    Note over T: No reply. The test allows this already
```

On a busy computer it failed 16 times in 200 on main (8013a5f), and 13 times in 200 on the branch of the scale fix. The
issue reports 79 in 100 on a busier one. The firmware is not at fault.

`update_mode_is_started_through_the_menu`, in the same file, sends its last click in the same way. It has not been seen to
fail.

## Decision

In both tests, the click that starts update mode may end with a closed connection instead of a reply. Any other failure,
such as a refused command or no answer in time, still fails the test.

Both tests use one new function in `update_mode.rs` for this click and the command after it. All other checks stay as they
are. In particular, each test still checks that update mode was started. The coaster saves that before it closes the
connection, so the check cannot come too early.

It goes in the same pull request as [DR-0071](DR-0071-wait-for-a-fresh-scale-reading.md), as the developer decided.

## User interface

None.

## Why this option

- A restart is what the test asks for, so a closed connection is a correct result of this click.
- The tests still fail if input is lost, because update mode is then not started.
- It changes only the two tests.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | CI fails at random, and real failures are then easier to overlook |
| Run the test again when it fails | No change to the test | It hides failures, and the rules do not allow it |
| Let the simulated coaster wait before it restarts | Each reply arrives | It depends on a time that is long enough, and makes each restart slower |
| Let `click` allow a closed connection everywhere | Nothing special in these tests | A crash during any other click could be missed |

## Consequences

Only the tests change. The firmware, stored data, the host tools and documents do not.

## Benefits

- CI no longer fails at random because of this.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The coaster crashes during this click, and the test takes that for a restart | Unlikely, minor | The check that update mode was started fails then, because the coaster saves that only when it restarts |

## Verification

The failing tests exist. Each is run 200 times on a busy computer, before and after the change.

| Check | Expected |
|---|---|
| `no_input_is_lost_just_after_the_first_start`, 200 times | Some fail before, none after |
| `update_mode_is_started_through_the_menu`, 200 times | None fail after |
| Both, with the last click left out by hand | Both fail, which shows that they still notice lost input |

## Changes to grounding documents

None.
