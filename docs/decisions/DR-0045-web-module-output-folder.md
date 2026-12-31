# DR-0045: Build the web module into the folder that the web page loads it from

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-31 |
| **Approved by** | *Name and date, once approved* |
| **Requirements** | None. The published web page (HOST-03) does not change |
| **Related** | Fixes [#70](https://github.com/paulhampson/smart-coaster-fw/issues/70). The web page tests come from [DR-0013](DR-0013-host-tool-tests.md) |

## Context

`AGENTS.md` says to build the web page module with `cargo xtask wasm --release`. The page loads it from
`web-interface/pkg`, but the command writes it to `smartcoaster-host-core/web-interface/pkg`. The page and its tests then
fail, or use an older module that was left in the right folder.

`xtask` passes the relative path `web-interface/pkg` to `wasm-pack`, which starts from the folder of the crate it builds.
This was confirmed by running the command. It affects two uses:

- **No `--output`:** the module goes to the wrong folder.
- **A relative `--output`,** such as the `-o ./dist` in the help text: it also goes inside `smartcoaster-host-core`.

CI did not find this, because it passes a full path.

## Decision

`xtask` always gives `wasm-pack` a full path.

| Command | Written to now | Written to after |
|---|---|---|
| `cargo xtask wasm` | `smartcoaster-host-core/web-interface/pkg` | `web-interface/pkg` in the repository, whichever folder the command is run from |
| `cargo xtask wasm -o ./dist` | `smartcoaster-host-core/dist` | `dist` in the folder the command is run from |
| `cargo xtask wasm -o /full/path` | `/full/path` | `/full/path` |

CI stops passing `--output`, so it runs the same command as a developer. In `.github/workflows/rust.yml`:

```diff
       - name: Build WASM using xtask
-        run: cargo xtask wasm --release --output $GITHUB_WORKSPACE/web-interface/pkg
+        run: cargo xtask wasm --release
```

The next steps in CI copy `web-interface` and test the page in a browser. If the module goes to the wrong folder again, the
`web` job fails.

## User interface

The coaster, the web page and the update tool do not change. One line that `cargo xtask wasm` prints to developers shows
the full path. For a repository in `/home/me/smart-coaster-fw`:

```text
Now:    ✓ WASM package built successfully at: web-interface/pkg
After:  ✓ WASM package built successfully at: /home/me/smart-coaster-fw/web-interface/pkg
```

## Why this option

- The documented command works as written.
- A relative `--output` means what it means in other command-line tools, and what the help text suggests.
- CI tests the default from now on.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | Following `AGENTS.md` gives failing web page tests |
| Change the default to `../web-interface/pkg` | One line | A relative `--output` still goes to the wrong folder. The printed path would confuse |
| Document `--output` with a full path in `AGENTS.md` | No code | Longer to type, and easy to forget. The default would stay useless |
| Fix `xtask` but leave CI as it is | CI does not change | Only the unit tests would check the default. Nothing would show that the page finds the module |

## Consequences

- Only `xtask/src/main.rs` and one line of the CI workflow change.
- The published page is built from the same files, in the same folder, as before.
- An old `smartcoaster-host-core/web-interface` folder is not removed. Git ignores its contents, and it can be deleted by
  hand.

## Benefits

- The web page tests can be run as `AGENTS.md` describes.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Someone relies on a relative `--output` starting from `smartcoaster-host-core` | Very unlikely, minor | Nothing in the repository does. The full path is printed |
| The CI change breaks publishing of the web page | Very unlikely, moderate | The `web` job tests the built page on every pull request, before anything is published |

## Verification

Unit tests in `xtask`, written first and seen to fail:

| Test | Checks |
|---|---|
| `wasm_goes_where_the_web_page_loads_it_by_default` | With no `--output`, `wasm-pack` is given the full path of `web-interface/pkg` in the repository |
| `relative_wasm_output_starts_from_the_current_folder` | `-o ./dist` gives a full path in the folder the command is run from |
| `full_wasm_output_path_is_kept` | A full path is passed on unchanged. This passes already, and guards against a regression |

Then `cargo xtask wasm --release` is run with no `--output`, followed by the web page tests, as `AGENTS.md` describes. The
`web` job in CI does the same.

No test on a coaster is needed, because no firmware changes.

## Changes to grounding documents

None.
