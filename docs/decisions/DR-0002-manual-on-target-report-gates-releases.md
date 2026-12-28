# DR-0002: Gate firmware releases on a manually produced on-target report

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-28 |
| **Approved by** | Paul Hampson, 2026-12-28 |
| **Requirements** | SYS-12 |
| **Related** | [Verification plan](../VERIFICATION_PLAN.md), section 8.2; DR-0001 |

*Written after the developer chose this route and the verification plan was updated. The gate is not built yet.*

## Context

Firmware should not be released until it has passed tests on a real coaster. The repository is public, so a GitHub runner
connected to the test rig could be made to run someone else's code. The rig is also only available when someone sets it up.

## Decision

A person runs the on-target tests against the files in the draft release. The run produces a report. A `publish` workflow
checks the report and publishes the release only if it is complete, passed, and matches those files.

```mermaid
sequenceDiagram
    actor Dev as Developer
    participant CI
    participant Draft as Draft release
    participant Rig
    Dev->>CI: push v* tag
    CI->>Draft: files and SHA256SUMS
    Dev->>Rig: start on-target tests
    Draft->>Rig: the exact files
    Rig->>Draft: report and evidence
    Dev->>CI: start publish workflow
    CI->>Draft: check report and checksums
    alt accepted
        CI->>Draft: publish
    else refused
        CI-->>Dev: reasons
    end
```

## Why this option

- Nothing from GitHub can run on the rig, so the main security risk goes away.
- The files released are the ones that were tested.
- The rig does not have to be always on.
- The evidence stays with the release.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Self-hosted GitHub runner on the rig | Fully automatic; results come straight from CI | Risk of running untrusted code from a public repository. The rig must stay online and be maintained |
| Self-hosted runner, with tags and approval only | Smaller risk | Depends on settings staying correct, and still needs the rig online |
| Manual checklist with no automatic check | Simple | Easy to miss a test, or to test different files from those released |
| No on-target gate | Fastest | Drivers, flash, the bootloader and timing would be released untested |

## Consequences

- A release needs someone with the rig, for about 90 minutes by the plan's target.
- The `release` job adds checksums. A new `publish` workflow and a report format are needed.
- Releases should be published only through that workflow.

## Benefits

- No route from the internet to the rig
- Missing, failed or mismatched tests are caught automatically
- A lasting record of what was tested

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A report is made up or edited | Unlikely, serious | Only people with write access can add one. Evidence is kept. Accepted: the gate cannot prove that tests were run |
| Someone publishes a draft by hand and skips the gate | Possible, serious | GitHub allows it. The rule is documented, and a missing report shows on the release |
| Releases are delayed because the rig is not available | Possible, minor | Trial runs on local builds before tagging |
| The gate has a fault and accepts a bad report | Unlikely, serious | Tests for every reason to refuse, written first |

## Verification

Tests written first: one accepted report, and one report for each reason to refuse in section 8.2 of the verification
plan. The report checker runs in CI as ordinary code.

## Changes to grounding documents

Already made in the verification plan (section 8) and SYS-12. None further.
