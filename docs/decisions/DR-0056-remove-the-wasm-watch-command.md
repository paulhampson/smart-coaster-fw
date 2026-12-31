# DR-0056: Remove the wasm-watch command

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | None. The published web page (HOST-03) does not change |
| **Related** | Fixes [#102](https://github.com/paulhampson/smart-coaster-fw/issues/102). [DR-0045](DR-0045-web-module-output-folder.md) corrected the output folder of `cargo xtask wasm` |

## Context

`cargo xtask wasm-watch` should build the web page module again each time its source changes. It always fails, for a
reason that is not about the source: it passes `--watch` to `wasm-pack build`, which has no such option and hands it on to
`cargo build`, which refuses it. This was confirmed with `wasm-pack` 0.15.2.

It has a second fault. It gives `wasm-pack` no output folder, so a module would go to `smartcoaster-host-core/pkg`. The
page loads it from `web-interface/pkg`.

Only the help text of `xtask` mentions the command. No other document, script or CI job uses it.

`cargo xtask wasm` does the same job, one build at a time, and writes to the right folder. On a 2026-12-31 cloud machine
its first build took 77 s, and a build after `smartcoaster-host-core/src/lib.rs` was touched took 1.3 s.

## Decision

Remove `wasm-watch` from `xtask`: the command, the function behind it and its line in the help text. To rebuild the module
after a change, run `cargo xtask wasm`.

## User interface

The coaster, the web page and the update tool do not change. The output of `xtask`, a tool for developers, changes in two
places.

**The end of `cargo xtask help`,** now:

```text
WASM/WEB EXAMPLES:
	cargo xtask wasm                                     # Build WASM (dev mode)
	cargo xtask wasm --release                           # Build WASM (release/optimized)
	cargo xtask wasm -o ./dist                           # Build WASM to custom directory
	cargo xtask wasm-watch                               # Watch WASM sources and rebuild

	cargo xtask help                                     # Show this help message
```

After:

```text
WASM/WEB EXAMPLES:
	cargo xtask wasm                                     # Build WASM (dev mode)
	cargo xtask wasm --release                           # Build WASM (release/optimized)
	cargo xtask wasm -o ./dist                           # Build WASM to custom directory

	cargo xtask help                                     # Show this help message
```

**`cargo xtask wasm-watch`,** now:

```text
👀 Watching smartcoaster-host-core for changes...
[INFO]: Checking for the Wasm target...
[INFO]: Compiling to Wasm...
error: unexpected argument '--watch' found
...
Error executing command: WASM watch failed
```

After, the same as any other unknown command, followed by the help text:

```text
Error parsing command: Unknown command: wasm-watch
```

Both end with exit code 1.

## Why this option

- Nobody can depend on a command that always fails.
- What it would save is small. A rebuild is one short command that takes about a second, and the page must be loaded again
  by hand in either case.
- There is less code to keep working. A watcher runs until it is stopped, so CI would not notice if it broke again.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | The help text goes on offering a command that cannot work |
| Watch the files in `xtask` with the standard library, by looking at their modification times about once a second | The command does what it says. No new dependency | More code and tests to keep, for a small saving. It must also know every folder that the module is built from, today `smartcoaster-host-core` and `smartcoaster-messages`, and would miss changes if that list went out of date |
| Watch the files with a crate, such as `notify` | Quicker to notice a change | As above, and a new dependency to review and keep up to date |
| Call a separate watching tool from `xtask` | Little code | One more tool for each developer to install. Anyone who has one can already use it to run `cargo xtask wasm` |

## Consequences

- Only `xtask/src/main.rs` changes.
- Firmware, stored data, host tools, CI and dependencies do not change.
- If a watch mode is wanted later, it needs a new record.

## Benefits

- Every command in the help text works as described, as far as the web page module is concerned.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Someone wanted the watch mode, and must now run a command after each change | Unlikely, minor | That is already the case today. `cargo xtask wasm` is next to it in the help text |

## Verification

A unit test in `xtask`, written first and seen to fail:

| Test | Checks |
|---|---|
| `wasm_watch_is_not_a_command` | `wasm-watch` is refused as an unknown command, and `wasm` is still accepted |

`cargo xtask help` and `cargo xtask wasm-watch` are then run, and their output compared with this record. `cargo xtask wasm`
is run to show that the module still goes to `web-interface/pkg`.

No test on a coaster is needed, because no firmware changes.

## Changes to grounding documents

None. They do not mention the command.
