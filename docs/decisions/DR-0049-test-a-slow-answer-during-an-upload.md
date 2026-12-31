# DR-0049: Test that a slow answer does not hang the web page upload

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | HOST-03. Its status does not change |
| **Related** | Closes [#99](https://github.com/paulhampson/smart-coaster-fw/issues/99), which [DR-0042](DR-0042-refuse-large-images-and-restart-updates.md) fixed |

## Context

If the coaster took more than 5 seconds to answer during an upload, the web page lost the answer. The page and the coaster
then waited for each other. After 5 seconds the page had started a second read while the first was still waiting, and the
first one took the answer.

DR-0042 removed the cause. The page now starts one read, and gives up if the coaster sends nothing for 10 seconds, or for
120 seconds after the last chunk.

The tests cover a coaster that never answers. None covers an answer that is slow but does arrive, so this fault could come
back unnoticed.

An earlier version of this record proposed another fix. It was approved, but DR-0042 was merged first, so that fix was never
merged.

## Decision

Add one web page test: an answer that arrives after 8 seconds is used, and the upload completes. The page itself does not
change.

Eight seconds is longer than the old limit of 5 seconds and shorter than the present one of 10.

## User interface

None. Users will see no difference.

## Why this option

- It guards the behaviour that issue #99 asks for.
- It is small, and moves the page's clock forward instead of waiting.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing, and close the issue | No work | Nothing would show that the fault has come back |
| Merge the earlier fix as well | None | The cause is gone, and it would bring back the limit of 120 seconds for a whole upload that DR-0042 removed |
| Also test a slow answer after the last chunk | Covers the longer limit too | It is the same code with another number, which the unit tests of the host session check |

## Consequences

- Only the web page tests change.
- The simulated coaster in the tests can hold back an answer until the test releases it.

## Benefits

- A change to the upload loop that loses slow answers fails in CI.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The test fails if the limit of 10 seconds is made shorter than 8 | Unlikely, minor | The failure is a useful reminder. The test can then be changed with the limit |

## Verification

| Test | Requirement | Checks |
|---|---|---|
| WEB: `carries on when a slow answer arrives` | HOST-03 | The upload completes with no errors in the log, and the coaster starts the new firmware |

The page is already fixed, so the test passes at once. To show that it can fail, it was run on the page from before DR-0042,
where the upload hangs and the test fails.

**Not tested:** a real coaster. It cannot be made to answer slowly without special firmware.

## Changes to grounding documents

None.
