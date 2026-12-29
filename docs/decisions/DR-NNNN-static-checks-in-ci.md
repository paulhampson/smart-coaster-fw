# DR-NNNN: Run the static checks in CI

| | |
|---|---|
| **Status** | Proposed. Waiting for the developer |
| **Date proposed** | 2026-12-29 |
| **Approved by** | *Name and date, once approved* |
| **Requirements** | SYS-05 |
| **Related** | [Dependency review of cargo-deny](../dependency-review/cargo-deny.md) |

## Context

The verification plan starts with static checks: format (ST-1), lint (ST-1), build (ST-2), size (ST-3) and dependencies
(ST-5). CI does only the builds today. The other checks would all fail or be missing if they were turned on now:

| Check | State on 2026-12-29 |
|---|---|
| Format | 62 of the Rust files differ from `rustfmt`: 602 lines added, 479 removed |
| Lint | About 80 `clippy` and compiler warnings: 53 in the application, 5 in the bootloader, the rest in the other crates |
| Size | No check. Application 211 KB flash and 32,520 bytes static RAM; bootloader 56 KB and 13,068 bytes |
| Dependencies | 3 crates with known vulnerabilities, all used only while building. Many "unsound" and "unmaintained" notices |

What limits the choice:

- `AGENTS.md` says not to reformat lines that are not otherwise being changed, but ST-1 fails on any difference.
- The application and bootloader have no automated tests yet, and no coaster is available for this work. Changes to
  firmware code could not be checked.
- Pull requests are merged by squashing, so separate commits in one pull request become one commit on `main`.

## Decision

Add a `static` job and a size check to the existing workflow. Reformat all Rust code once. Do not change firmware
behaviour.

1. **Format.** Run `cargo fmt --all` once, as its own commit in the pull request. After that CI runs
   `cargo fmt --all --check`. The rule in `AGENTS.md` changes to match.
2. **Lint.** CI runs `cargo clippy` with `-D warnings` on the host crates, with their tests, and on each firmware crate
   for `thumbv6m-none-eabi`. The kinds of `clippy` finding that exist today are allowed by name in `[lints.clippy]` in each
   crate's `Cargo.toml`. An open item tracks removing them. Three unused imports are deleted, one unused enum value is
   marked as expected, and the six findings in `xtask` are fixed.
3. **Size.** A new command, `cargo xtask size [bootloader|application|both]`, reads the built ELF files with
   `arm-none-eabi-size`. It fails if the bootloader is over 64 KB less 256 bytes, the application is over 2 MB, or static
   RAM is more than 10% over the figure in `firmware-size-baseline.txt`. `cargo xtask size --update` rewrites that file.
   CI runs it in the `build` job, straight after each firmware build.
4. **Dependencies.** CI runs `cargo deny` 0.22.3 with a new `deny.toml`:
    - It fails on a known vulnerability, a licence that is not on the list, or a crate from a source that is not on the
      list.
    - It reports unsound, unmaintained and yanked crates without failing. An open item tracks looking into them.
    - The licence list is Apache-2.0 (also with the LLVM exception), BlueOak-1.0.0, BSD-2-Clause, BSD-3-Clause, GPL-3.0,
      MIT, MPL-2.0, Unicode-3.0, Unlicense and Zlib.
    - The allowed git sources are the two used today, `assign-resources` and `simple-embedded-graphics-menu`.
    - This repository's own crates are marked `publish = false`, so that their missing or old-style licence names are
      not checked.
5. **Fix the three vulnerable crates** by updating `Cargo.lock`: `crossbeam-epoch` to 0.9.21, `libz-sys` to 1.1.33 and
   `url` to 2.5.9, with three small crates that `url` needs. None of them is part of the
   firmware, the command-line tool or the web page: all are used only while building. The bootloader comes out
   identical. The application does not: its code section is 84 bytes smaller, with functions in a different order. The
   likely cause is that the icon crate is rebuilt, because `crossbeam-epoch` is used by its build script. This was not
   proven.
6. **Releases.** The `release` job also waits for `static`.

```mermaid
flowchart LR
    ev["Pull request,<br/>push to main, tag"] --> st["static<br/>format, lint, dependencies"]
    ev --> fw["build<br/>firmware, then size check"]
    ev --> other["other builds<br/>as today"]
    st -- "v tag" --> rel["release"]
    fw -- "v tag" --> rel
    other -- "v tag" --> rel
```

ST-4 (no test commands in the release image) needs the test image, and ST-6 (requirement coverage) needs the tests. Both
are left for later.

## Why this option

- All new code is checked strictly from the first day, except for the kinds of finding already present in that crate.
- Formatting everything once ends the conflict for good. It was checked to be safe: the bootloader is identical in code
  and data. In the application the instructions are identical. Only log message numbers and source line numbers differ.
- Firmware code is not edited to please `clippy` while nothing can test it. Applying `clippy`'s automatic fixes was tried,
  and it does change the compiled firmware.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | The plan's first layer stays missing, and problems keep building up |
| Format in a separate pull request first | The history on `main` keeps formatting apart from the rest | Two merges, in order, for one purpose. Still a good choice if a clean `git blame` matters |
| Check the format of changed lines only | No large reformat | Needs an extra tool, is unreliable, and mixed formatting stays |
| Fix every `clippy` finding now | No list of allowed findings | Changes about 56 places in untested firmware with no coaster to check on |
| Mark each finding with `#[expect]` | Strict for all new code | About 70 marks spread over the code |
| Fail on unsound and unmaintained crates too | Stricter | Most have no fix we can apply, because other crates need the old versions. CI would need a long ignore list |
| Run the size check in the `static` job | Matches the plan as written | It would have to build the firmware again, or wait for the `build` job and delay the quick checks |

## Consequences

- Every pull request must be formatted and free of new warnings before it is merged.
- Branches open when this merges will have conflicts. Running `cargo fmt --all` on the branch first makes them small.
- `git blame` shows the reformat on the lines it touched.
- No change to stored data, the bootloader protocol or what users see.

## Benefits

- Format, lint, size, licence and vulnerability problems are found before merging.
- Growth in static RAM is noticed and must be accepted on purpose.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A new stable Rust release adds a lint and CI fails with no code change | Likely a few times a year, minor | Fix the finding in the next change. Pin the Rust version if it becomes a nuisance |
| A new advisory fails CI, including on a release tag | Possible, minor | Update the crate, or add an ignore with a reason and an open item |
| The list of allowed lints hides new findings of the same kind | Likely, minor. They are about style, not errors | Remove lints from the list as the code gets tests |
| The `Cargo.lock` update changes the application's code layout, and this is not tested on a coaster | Certain, but a fault is unlikely | No firmware crate changes version. Try the firmware on a coaster before the next release |
| Static RAM differs slightly between compiler versions | Likely, minor | The 10% margin covers it |

## Verification

- Unit tests in `xtask` for the size check are written first: reading the tool's output, each limit at and just over its
  edge, RAM growth at and just over 10%, and a missing or damaged baseline. CI runs them in the `static` job.
- Format, lint and dependency checks were each seen to fail on today's code, and must pass after the change.
- The compiled firmware is compared before and after, separately for the source changes and the `Cargo.lock` update. The
  source changes must leave the instructions the same, apart from log message numbers.
- Not tested: nothing is run on a coaster.

## Changes to grounding documents

No requirement changes. The exact changes to the verification plan and architecture, and to `AGENTS.md`. Applied after
approval.

```diff
diff --git a/AGENTS.md b/AGENTS.md
index 4b8bfc6..b814ecb 100644
--- a/AGENTS.md
+++ b/AGENTS.md
@@ -130,2 +130,5 @@ Dependencies already in use when this rule was added have not been reviewed.
 | Build the web page module | `cargo xtask wasm --release` |
+| Check formatting | `cargo fmt --all --check` |
+| Check firmware size, after building | `cargo xtask size` |
+| Check dependencies | `cargo deny check -W unsound -W unmaintained` |
 | List all commands | `cargo xtask help` |
@@ -138,4 +141,5 @@ Dependencies already in use when this rule was added have not been reviewed.
     for it. Do not assume it has failed.
-- **Formatting:** much of the existing code does not match `rustfmt`. Format the code you write, but do not reformat lines
-  you are not otherwise changing.
+- **Formatting:** all code matches `rustfmt`, and CI checks it. Run `cargo fmt --all` before you commit.
+- **Lint:** CI fails on any `clippy` warning. The `[lints.clippy]` list in a crate's `Cargo.toml` allows findings that were
+  there when the check was added. Do not add to it. Remove a lint once its findings are fixed.
 - **Licence header:** start each new source file with the header used in the other source files.
diff --git a/docs/ARCHITECTURE.md b/docs/ARCHITECTURE.md
index d87d3aa..4ea2a33 100644
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ -946,3 +946,3 @@ A hard fault in the bootloader resets the device.
 `cargo xtask` wraps the build, flash, run and attach commands for each target, and creates the `.bin` files that the
-update tools send.
+update tools send. `cargo xtask size` checks the built firmware against its flash limits and static RAM baseline.
 
@@ -955,3 +955,4 @@ flowchart TD
     subgraph builds["CI jobs, run every time"]
-        fw["build<br/>bootloader, application"]
+        st["static<br/>format, lint, dependencies"]
+        fw["build<br/>bootloader, application, size check"]
         cli["build-loader-cli-multi<br/>Linux, Windows, macOS"]
@@ -960,3 +961,4 @@ flowchart TD
 
-    fw -- "v tag only" --> rel["release<br/>draft GitHub release"]
+    st -- "v tag only" --> rel["release<br/>draft GitHub release"]
+    fw -- "v tag only" --> rel
     cli -- "v tag only" --> rel
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
index ef236b7..e102f06 100644
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -67,3 +67,4 @@ Three decisions shape the plan:
 
-- CI builds the bootloader, application, command-line tool and web page, but runs no tests.
+- CI builds the bootloader, application, command-line tool and web page, and runs the L0 static checks except ST-4 and
+  ST-6. It runs no product tests.
 - The only two tests in the repository are placeholders.
@@ -113,3 +114,3 @@ settings can be faked without further change.
 |---|---|---|
-| ST-1 | `cargo fmt --check` and `cargo clippy` for host and `thumbv6m-none-eabi` | Any difference or warning |
+| ST-1 | `cargo fmt --check` and `cargo clippy` for host and `thumbv6m-none-eabi` | Any difference, or any warning not in the crate's list of allowed existing findings (`[lints.clippy]` in its `Cargo.toml`) |
 | ST-2 | Build bootloader, application (release and `test-cli`), command-line tool on three systems, and WASM | A build fails |
@@ -117,3 +118,3 @@ settings can be faked without further change.
 | ST-4 | The release image contains no test command code | A `test_cli` symbol is found |
-| ST-5 | `cargo deny` | A dependency has a known vulnerability or an incompatible licence |
+| ST-5 | `cargo deny` | A dependency has a known vulnerability, an incompatible licence, or comes from an unapproved source. Unsound, unmaintained and yanked dependencies are reported but do not fail |
 | ST-6 | Requirement coverage (section 9) | An Implemented or Partial requirement has no test |
@@ -446,3 +447,3 @@ flowchart LR
 |---|---|---|---|
-| `static` | ST-1, ST-3 to ST-6 | Every pull request, push to `main` and tag | 5 min |
+| `static` | ST-1, ST-4 to ST-6 | Every pull request, push to `main` and tag | 5 min |
 | `unit and component` | UT, CT, UI | Same | 5 min |
@@ -450,3 +451,3 @@ flowchart LR
 | `web` | WEB | Same | 5 min |
-| `build` | ST-2; stores the release files and the test image | Same | As today |
+| `build` | ST-2, then ST-3 on the files it built; stores the release files and the test image | Same | As today |
 | `release` | Creates the draft, as today, and adds `SHA256SUMS` covering the release files and the test image | `v*` tag, after all the jobs above | 1 min |
```
