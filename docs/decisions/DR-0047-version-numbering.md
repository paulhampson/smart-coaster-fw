# DR-0047: Give each firmware release one version, and mark development builds with 999

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-31 |
| **Approved by** | *Name and date, once approved* |
| **Requirements** | New: SYS-13. Affects SET-12 and BOOT-07, whose text does not change |
| **Related** | [#74](https://github.com/paulhampson/smart-coaster-fw/issues/74). Settles [OI-0016](../OPEN_ITEMS.md). Builds on [DR-0023](DR-0023-exchange-real-versions.md) |

This record proposes options for five questions. The developer chooses one for each. The rest of the record describes
the recommended set, **1A, 2A, 3A, 4A, 5A**. It will be corrected to match if other options are chosen.

## Context

Versions do not tell builds apart today:

| Part | Version in `Cargo.toml` | In release v2026.1.0 | Where it can be seen |
|---|---|---|---|
| Application | 0.3.1 | 0.3.1 | About screen, and the log of an update |
| Bootloader | 0.4.0 | 0.4.0 | The log of an update |
| Command-line tool | 0.3.1 | 0.3.1 | Nowhere |
| Web page | None. It takes the number from its tag | Has its own tags, now web-interface-v2026.1.1 | Foot of the page |

- Users know the release as v2026.1.0, but the About screen calls the same firmware 0.3.1.
- `main` has changed a lot since that release, and still has the same versions.
- Up to v0.3.0, the application's version was the same as the release tag. In v2026.1.0 it was not.

What limits the choice:

- An update sends three whole numbers, each up to 65535. There is no room for text such as `-dev`.
- 0.0.0 means "not known" in an update (DR-0023).
- Coasters in use keep their old bootloader when the application is updated.
- Several changes are often in progress at once. If each raised the version, they would conflict with each other.

## The five choices

### 1. One version, or one for each part?

| Option | Benefits | Drawbacks |
|---|---|---|
| **1A. One version for all files in a firmware release (recommended).** The web page keeps its own | One number to raise, and it is the one users know. Files with the same number belong together | The bootloader's number goes up even when its code did not change |
| 1B. Each part keeps its own | A number changes only when that part changes | Three numbers to raise and check. Someone must decide which parts changed, and shared code changes several. Users must look up which numbers are in a release |
| 1C. One version for everything, with the web page | Only one number exists | The page holds the latest published firmware, so it must be published after it. A change to the page alone would need a firmware release |

### 2. How does `Cargo.toml` relate to the release tag?

| Option | Benefits | Drawbacks |
|---|---|---|
| **2A. The same number: tag `v2026.2.0` is built from version `2026.2.0` (recommended)** | The About screen, the update log and the release page agree | The version must be set before the tag is pushed |
| 2B. Separate numbers, as today | No change | Two names for the same firmware |
| 2C. No number in `Cargo.toml`. The build takes it from the tag | Nothing to raise | A build from a downloaded copy, or a CI build without tags, does not know its version. The build becomes more complicated |

2B goes with 1B. 2A and 2C need 1A or 1C.

The form stays as in v2026.1.0: **year, number of the release in that year, number of the fix**. The first release of
2027 is 2027.1.0.

### 3. When is it raised, and by whom?

| Option | Benefits | Drawbacks |
|---|---|---|
| **3A. Twice for each release, by pull request: to the release number just before the tag, and to a development number just after (recommended).** The developer decides to release. The developer, or an agent that was asked to, makes the pull requests | Ordinary changes never touch the version. The commit that is released is reviewed like any other | Two small pull requests for each release |
| 3B. Every change that alters the firmware raises it | Every merged change has its own number | Changes in progress conflict with each other. It is easy to forget |
| 3C. Once, just before a release | One pull request | Development builds have the number of the last release. This is today's problem |
| 3D. CI raises it when a tag is pushed | No work by hand | CI needs to write to `main`, and the tagged commit has the old number |

### 4. How is a development build told apart?

The examples are for development after v2026.1.0, when the next release will be v2026.2.0.

| Option | About screen | Update log | Benefits | Drawbacks |
|---|---|---|---|---|
| **4A. The last release, with 999 as the fix number, and `-dev` (recommended)** | 2026.1.999-dev | 2026.1.999 | Always different from a release. Sorts after the last release and its fixes, and before the next one | 999 is a rule that people must know. No release can have 999 fixes |
| 4B. The next release, with `-dev` | 2026.2.0-dev | 2026.2.0 | A common way to do it | The update log shows the same number for a development build as for the release. The next number must be guessed |
| 4C. 0.0.0 | 0.0.0-dev | 0.0.0 | Very simple. Never raised after a release | The same as "not known", so BOOT-07 is not met for these builds. Sorts before every release |
| 4D. Only by the commit and tag on the About screen | As the release | As the release | No work | The numbers do not tell builds apart |

With every option, two development builds are told apart by the commit on the About screen, as today.

### 5. Should CI check?

| Option | Benefits | Drawbacks |
|---|---|---|
| **5A. On every run, and against the tag when a release tag is pushed (recommended)** | A wrong tag makes no release. A forgotten development number is noticed at the next pull request | After a release, other pull requests fail until the development number is merged |
| 5B. Only when a release tag is pushed | Simple. A wrong tag makes no release | Nothing notices if the development number is forgotten |
| 5C. No check | No work | v2026.1.0 shows that the numbers can drift apart |

## Decision

Everything in a `v*` release has one version, which is the same as its tag. Between releases, the version is that of the
last release with 999 as the fix number, and ends in `-dev`. CI checks both.

```mermaid
flowchart LR
    r1["2026.1.0<br/>tag v2026.1.0"] --> d1["2026.1.999-dev<br/>development"]
    d1 -- "pull request<br/>before the release" --> r2["2026.2.0<br/>tag v2026.2.0"]
    r2 -- "pull request<br/>after the tag" --> d2["2026.2.999-dev<br/>development"]
```

### Rules

- **To release:** merge a pull request that sets the version, then tag that commit on `main`. Next, merge a pull request
  that sets the development version.
- **A number is used once.** If a draft release fails its on-target tests, the corrected one gets the next fix number. If
  CI refuses the tag, no release was made, so the tag can be deleted and the number used.
- **Changing only the version, by these rules, needs no decision record of its own.**
- **The web page** keeps its own `web-interface-v*` tags, in the same form. Its number comes only from the tag.
- **Other crates,** such as `smartcoaster-core`, are not released by themselves. Their versions mean nothing and are not
  raised.

### What changes

| Part | Change |
|---|---|
| Root `Cargo.toml` | Holds the version, once |
| Application, bootloader, command-line tool | Take their version from it, with `version.workspace = true` |
| `cargo xtask build application` | Its check of the `.bin` file reads the version from the new place |
| `cargo xtask check-version` | New. Makes the checks below |
| `.github/workflows/rust.yml` | The `static` job runs it. The `release` job already waits for that job |

`cargo xtask check-version` fails if:

- the application, bootloader or command-line tool has a version of its own
- the version is neither a release version, such as 2026.2.0, nor a development version, such as 2026.1.999-dev
- it is a release version whose tag is already on another commit. This shows that the development version was forgotten
- it is given a tag, as CI does for `v*` tags, and the tag is not `v` followed by a release version equal to this one

The first version by these rules follows v2026.1.0, so it is 2026.1.999-dev.

## User interface

The first line of the About screen shows the new number. Nothing else on the screen, the LEDs or the web page changes.
These pictures are from the real screen code. The left one is the screen as it opens. The right one is after 22 redraws,
when the long lines have scrolled to the version. The commit and tag are examples.

Development build, now:

![Now: v0.3.1](../images/decisions/DR-0047-before.png)

Development build, after:

![After: v2026.1.999-dev](../images/decisions/DR-0047-after.png)

Release build, after:

![Release: v2026.2.0](../images/decisions/DR-0047-release.png)

The most detailed log of an update shows the numbers too. This is an example of a development build of the application,
sent to a coaster with the bootloader of release v2026.2.0. The lines are shortened.

```text
now:   HelloResp { mode: Bootloader, version: VersionNumber { major: 0, minor: 4, patch: 0 } }
       ReadyToDownload { image_size_bytes: ..., version: VersionNumber { major: 0, minor: 3, patch: 1 }, hash: ... }

after: HelloResp { mode: Bootloader, version: VersionNumber { major: 2026, minor: 2, patch: 0 } }
       ReadyToDownload { image_size_bytes: ..., version: VersionNumber { major: 2026, minor: 2, patch: 999 }, hash: ... }
```

## Why this option

- The number on the coaster is the number on the release page.
- A release and a development build differ everywhere, including in an update, which has no room for `-dev`.
- Only one line changes for a release, and CI notices if it is wrong or forgotten.

## Alternatives considered

The tables above give the alternatives for each choice.

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | Development builds look like releases, and OI-0016 stays open |
| Add a "development" mark to the update message or the version block | Exact | Changes a format that released bootloaders and tools use |

## Consequences

- Version numbers jump from 0.x to 2026.x. They still go up.
- The bootloader's number no longer says whether the bootloader changed. The release notes must say when it did.
- A coaster can have an old bootloader and new application, so their numbers can differ.
- After each release, other pull requests fail the check until the development version is merged.
- Stored data and the update format do not change. There is no new dependency.

## Benefits

- One number to look after instead of three.
- A later bootloader could compare versions, because they sort correctly.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Someone takes 2026.1.999 for a real release | Unlikely, minor | The About screen also shows `-dev`. The documents explain 999 |
| The larger numbers upset a released bootloader | Very unlikely, serious | DR-0023 checked that released bootloaders read these numbers and do not use them. A test runs a whole transfer with them |
| The check cannot see the tags in CI, and so passes | Unlikely, minor | CI fetches the tags first, and that step fails if it cannot |

## Verification

These tests are written first, and seen to fail.

| Test | Requirement |
|---|---|
| **ST-7:** unit tests in `xtask` cover each reason to fail above, and a correct release and development version | SYS-13 |
| **ST-7:** the command run on this repository, with no tag, the right tag and a wrong tag | SYS-13 |
| **ST-2:** the existing tests of the `.bin` file check, changed to read the version from the new place | BOOT-07 |
| **XFR:** a whole transfer with versions 2026.2.0 and 2026.1.999 | BOOT-07 |

**On a coaster:** the bench's smoke job, with the final build.

**Not tested:** a real release tag, because pushing one makes a draft release. The first release will show it.

## Changes to grounding documents

Applied after approval.

````diff
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
@@ after SYS-12 @@
+| SYS-13 | The application, bootloader and command-line tool in a firmware release shall have the version in the release tag, and development builds shall have a version that no release has. | Implemented | `cargo xtask check-version`, `rust.yml` |
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ 8.4 Message format, "Versions" @@
-  that does not hold its version. Neither side acts on the version it receives.
+  that does not hold its version. A third number of 999 means a development build (section 9). Neither side acts on the
+  version it receives.
@@ 9. Build and release @@
-requirement that is built has a test.
+requirement that is built has a test. `cargo xtask check-version` checks the version, as described below.
@@ at the end of section 9 @@
+### Versions
+
+The root `Cargo.toml` holds one version for the application, bootloader and command-line tool. It has the form year,
+release in that year, fix. The versions of the other crates are not used.
+
+| When | Version | Tag |
+|---|---|---|
+| Release | 2026.2.0 | `v2026.2.0` |
+| Development after that release | 2026.2.999-dev | None |
+
+To make a firmware release:
+
+1. Merge a pull request that sets the release version.
+2. Push the `v` tag for that commit. CI makes no release if the tag and version differ.
+3. Merge a pull request that sets the development version. Until then, the check fails for other pull requests.
+
+Never use a number again once it has a draft release. If the draft fails its tests, use the next fix number. Say in the
+release notes whether the bootloader has changed, because its number does not show it.
+
+The web page takes its version from its own `web-interface-v` tag, which has the same form.
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ 3.1 @@
+| ST-7 | Versions: `cargo xtask check-version` | A released part has a version of its own, the version has the wrong form, a release version is used again after its tag, or a release tag and the version differ |
@@ 8.1 @@
-| `static` | ST-1, ST-4 to ST-6 | Every pull request, push to `main` and tag | 5 min |
+| `static` | ST-1, ST-4 to ST-7 | Every pull request, push to `main` and tag | 5 min |
@@ 8.2 @@
-1. Push the `v*` tag. CI builds and tests, then creates the draft release.
+1. Set the release version and push the `v*` tag, as section 9 of the architecture says. CI builds and tests, then
+   creates the draft release.
@@ 9 @@
+| SYS-13 | ST-7 | RT-01 |
--- a/docs/UI_SPECIFICATION.md
+++ b/docs/UI_SPECIFICATION.md
@@ 7.6 About @@
-commit means the firmware was built with uncommitted changes. If there is no release tag, `No tag` is shown.
+commit means the firmware was built with uncommitted changes. If there is no release tag, `No tag` is shown. A version
+that ends in `.999-dev` is a development build, made after the release that the first two numbers name.
--- a/AGENTS.md
+++ b/AGENTS.md
@@ Working in the code, table of commands @@
+| Check the version | `cargo xtask check-version` |
@@ Working in the code, list @@
+- **Versions:** the root `Cargo.toml` holds the version of all released parts. Change it only when the developer asks for
+  a release or for the development version after one, as section 9 of the architecture describes. That needs no decision
+  record of its own.
````

OI-0016 is closed in the same change.
