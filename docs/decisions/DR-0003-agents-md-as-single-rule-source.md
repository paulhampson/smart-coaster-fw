# DR-0003: Keep agent rules in AGENTS.md, and point CLAUDE.md to it

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-28 |
| **Approved by** | Paul Hampson, 2026-12-28 |
| **Requirements** | None |
| **Related** | [AGENTS.md](../../AGENTS.md) |

*The developer asked for these files directly, so they were added together with this record.*

## Context

AI agents need clear rules for working here: follow the grounding documents, test first, and get approval. Different tools
look for different files. Claude Code looks for `CLAUDE.md`. The first version of the rules also lacked three facts about
building the firmware that cost time when they are not known.

## Decision

Keep all rules in `AGENTS.md`. `CLAUDE.md` holds one line, `@AGENTS.md`, which imports it. Add the build notes to
`AGENTS.md`: do not set `CARGO_TARGET_DIR`, `arm-none-eabi-objcopy` is required, and a first build is slow.

## Why this option

One copy of the rules cannot disagree with itself, and other tools can read `AGENTS.md` directly.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No extra file | Claude Code may not see the rules |
| Full copy of the rules in `CLAUDE.md` | Works without an import | Two copies would drift apart |
| Only `CLAUDE.md` | One file | Other tools may not read it |
| A symbolic link | One copy | Can be awkward on Windows |

## Consequences

Rules are changed only in `AGENTS.md`. `CLAUDE.md` should stay as one line.

## Benefits

- The same rules for every tool
- Fewer failed or repeated firmware builds

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A tool ignores both files | Possible, moderate | The developer still approves records and reviews changes |
| Rules go out of date | Possible, moderate | Correct them through a new record when noticed |

## Verification

No automated test, as these are instructions. The build notes come from a build made on 2026-12-28.

## Changes to grounding documents

None.
