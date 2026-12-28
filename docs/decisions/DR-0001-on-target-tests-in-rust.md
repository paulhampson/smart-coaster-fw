# DR-0001: Write the on-target tests in Rust

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-28 |
| **Approved by** | Paul Hampson, 2026-12-28 |
| **Requirements** | SYS-09, SYS-10, SYS-12 |
| **Related** | [Verification plan](../VERIFICATION_PLAN.md), section 6.1; DR-0002; OI-0002 |

*Written after the developer chose this route and the verification plan was updated. No test code exists yet.*

## Context

The on-target tests control a real coaster over SWD, UART and USB. Every test records the `defmt` log over SWD, and many
also read the display or operate the button over the same probe at the same time. The rest of the project is in Rust.

## Decision

Write the on-target tests as one Rust program, `smartcoaster-on-target`, in this workspace. It holds a single `probe-rs`
connection for the whole run and has its own list of tests, run one at a time.

```mermaid
flowchart LR
    tests["Tests"] --> c["Coaster interface"]
    c --> real["Real coaster<br/>UART, SWD, USB"]
    c --> sim["Simulated coaster<br/>pseudo-terminal, in CI"]
    shared["Shared crates<br/>messages, log, settings,<br/>image comparison"] --> tests
```

## Why this option

- One program can share one probe connection between the log, the display and the inputs.
- Tests use the project's own types and image comparison, so there is no second copy to drift.
- The same tests can run in CI against the simulated coaster.
- There is one toolchain to install and maintain.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Python with `pytest`, calling the `probe-rs` command | Quick to write and change; good fixtures; JUnit built in | Each call needs the probe, which is likely to clash with the running log. Message, log and image code would need second copies. Adds a Python environment |
| Python with pyOCD as a library | Could also hold one connection | Same duplicated code and extra environment. `defmt` decoding from its Python interface was not confirmed |
| Rust with `cargo test` or `cargo nextest` | Familiar; `nextest` writes JUnit | `nextest` starts a process per test, so it would reconnect every time. `cargo test` gives little control over order, clean-up and reporting |
| Test by hand | No code to write | Slow, hard to repeat, and gives no evidence a gate can check |

## Consequences

- A new workspace crate and `cargo xtask on-target` commands.
- We write our own test runner, clean-up and report output.
- `probe-rs`, and any other new crate, needs a dependency review before it is added.

## Benefits

- Reliable use of the probe
- Less duplicated code
- System tests developed in CI, then reused on hardware

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Writing and changing tests is slower than in Python | Likely, minor | `cargo xtask on-target shell` for trying commands by hand |
| The `probe-rs` library changes between versions | Likely, minor | Keep it behind the `Coaster` interface and update it deliberately |
| Our own runner has faults that hide failures | Unlikely, serious | Test the runner itself, including tests that must fail, panic and time out |
| Reading memory while the log is being read does not work as expected | Unlikely, serious | Try it first in stage 4, with OI-0002 |

## Verification

The runner gets its own off-device tests, written first: a failing, panicking or timed-out test is reported as failed, and
the run continues. The tests it runs are listed in sections 3.5 and 7 of the verification plan.

## Changes to grounding documents

Already made in the verification plan (section 6.1). None further.
