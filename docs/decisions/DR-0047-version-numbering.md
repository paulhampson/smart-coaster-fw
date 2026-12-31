# DR-0047: Number releases as a package, and keep a version for each part

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-31 |
| **Approved by** | *Name and date, once approved* |
| **Requirements** | New: SYS-13. Changed: SET-12, BOOT-07, SYS-06 |
| **Related** | [#74](https://github.com/paulhampson/smart-coaster-fw/issues/74). Settles [OI-0016](../OPEN_ITEMS.md), and part of [OI-0009](../OPEN_ITEMS.md). Builds on [DR-0023](DR-0023-exchange-real-versions.md) |

The first version of this record gave options for five questions. On 2026-12-31, Paul Hampson:

- chose **1B, 2A, 3A, 4A and 5A**
- asked for a document that describes the release process and its checks
- asked for a suffix of up to 5 characters in the version fields, for `dev`, `rcN`, `alpha` and `beta`
- decided that the date-style number in the tag is the version of the whole package, that the application keeps a version
  of its own, and that the About screen shows the package version and the individual parts
- asked for an arrow on the About screen, to show that the user can move up and down

The record now describes those choices, and waits for approval.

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

- An update sends three whole numbers, each up to 65535. Today it cannot send text such as `-dev`.
- 0.0.0 means "not known" in an update (DR-0023).
- Coasters in use keep their old bootloader when the application is updated.
- Several changes are often in progress at once. If each raised the version, they would conflict with each other.

## The five choices

### 1. One version, or one for each part?

| Option | Benefits | Drawbacks |
|---|---|---|
| 1A. One version for all files in a firmware release. The web page keeps its own | One number to raise, and it is the one users know. Files with the same number belong together | The bootloader's number goes up even when its code did not change |
| **1B. Each part keeps its own (chosen)** | A number changes only when that part changes | Three numbers to raise and check. Someone must decide which parts changed, and shared code changes several. Users must look up which numbers are in a release |
| 1C. One version for everything, with the web page | Only one number exists | The page holds the latest published firmware, so it must be published after it. A change to the page alone would need a firmware release |

### 2. How does `Cargo.toml` relate to the release tag?

| Option | Benefits | Drawbacks |
|---|---|---|
| **2A. The same number: tag `v2026.2.0` is built from version `2026.2.0` (chosen, for the package version)** | The About screen, the update log and the release page agree | The version must be set before the tag is pushed |
| 2B. Separate numbers, as today | No change | Two names for the same firmware |
| 2C. No number in `Cargo.toml`. The build takes it from the tag | Nothing to raise | A build from a downloaded copy, or a CI build without tags, does not know its version. The build becomes more complicated |

**1B and 2A together.** The number in the tag is the **package version**: the version of the release as a whole. It is
separate from the versions of the parts. So a release has four versions, and only the package version equals the tag.

- The package version has the form **year, number of the release in that year, number of the fix**, as in v2026.1.0. The
  first release of 2027 is 2027.1.0.
- The application, bootloader and command-line tool carry on from 0.3.1, 0.4.0 and 0.3.1.

### 3. When is it raised, and by whom?

| Option | Benefits | Drawbacks |
|---|---|---|
| **3A. Twice for each release, by pull request: to the release number just before the tag, and to a development number just after (chosen).** The developer decides to release. The developer, or an agent that was asked to, makes the pull requests | Ordinary changes never touch the version. The commit that is released is reviewed like any other | Two small pull requests for each release |
| 3B. Every change that alters the firmware raises it | Every merged change has its own number | Changes in progress conflict with each other. It is easy to forget |
| 3C. Once, just before a release | One pull request | Development builds have the number of the last release. This is today's problem |
| 3D. CI raises it when a tag is pushed | No work by hand | CI needs to write to `main`, and the tagged commit has the old number |

### 4. How is a development build told apart?

The examples are for development after v2026.1.0, when the next release will be v2026.2.0.

| Option | About screen | Numbers in an update | Benefits | Drawbacks |
|---|---|---|---|---|
| **4A. The last release, with 999 as the fix number, and `-dev` (chosen)** | 2026.1.999-dev | 2026.1.999 | Always different from a release. Sorts after the last release and its fixes, and before the next one | 999 is a rule that people must know. No release can have 999 fixes |
| 4B. The next release, with `-dev` | 2026.2.0-dev | 2026.2.0 | A common way to do it | The update log shows the same number for a development build as for the release. The next number must be guessed |
| 4C. 0.0.0 | 0.0.0-dev | 0.0.0 | Very simple. Never raised after a release | The same as "not known", so BOOT-07 is not met for these builds. Sorts before every release |
| 4D. Only by the commit and tag on the About screen | As the release | As the release | No work | The numbers do not tell builds apart |

With the new suffix, an update also says `dev`. The number 999 is still needed, because released bootloaders and tools
read only the numbers, and because it makes development builds sort correctly.

With every option, two development builds are told apart by the commit on the About screen, as today.

### 5. Should CI check?

| Option | Benefits | Drawbacks |
|---|---|---|
| **5A. On every run, and against the tag when a release tag is pushed (chosen)** | A wrong tag makes no release. A forgotten development number is noticed at the next pull request | After a release, other pull requests fail until the development number is merged |
| 5B. Only when a release tag is pushed | Simple. A wrong tag makes no release | Nothing notices if the development number is forgotten |
| 5C. No check | No work | v2026.1.0 shows that the numbers can drift apart |

## Decision

A release is a package with a version of its own, which is the same as the tag. The application, bootloader and
command-line tool each keep their own version too. Between releases, every version has 999 as its last number and ends
in `-dev`. The About screen shows the package, application and bootloader versions. Updates send the suffix too. CI
checks the versions.

```mermaid
flowchart LR
    subgraph r1["Tag v2026.1.0"]
        a1["Package 2026.1.0<br/>Application 0.3.1<br/>Bootloader 0.4.0<br/>Tool 0.3.1"]
    end
    subgraph d1["Development, no tag"]
        a2["Package 2026.1.999-dev<br/>Application 0.3.999-dev<br/>Bootloader 0.4.999-dev<br/>Tool 0.3.999-dev"]
    end
    subgraph r2["Tag v2026.2.0"]
        a3["Package 2026.2.0<br/>Application 0.4.0, changed<br/>Bootloader 0.5.0, changed<br/>Tool 0.3.1, not changed"]
    end
    r1 --> d1 -- "pull request<br/>before the release" --> r2
```

### Rules

- **To release:** merge a pull request that sets the versions, then tag that commit on `main`. Next, merge a pull request
  that sets the development versions.
- **The package** always gets a new version, because it names the release.
- **Each part** gets a new version only if it changed since the last full release. If not, it goes back to the version it
  had in it. A new package version alone does not count as a change of the application.
- **A release before the final one** has a suffix: `-alpha`, `-beta`, or `-rc1` to `-rc999`. Its tag has the same suffix,
  such as `v2026.2.0-rc1`. GitHub marks it as a pre-release, so the web page and "latest release" links do not offer
  it. Afterwards, the development versions still follow the last full release.
- **A version is used once.** If a draft release fails its on-target tests, the corrected one gets a new version. If CI
  refuses the tag, no release was made, so the tag can be deleted and the version used.
- **Changing only the versions, by these rules, needs no decision record of its own.**
- **The web page** keeps its own `web-interface-v*` tags. Its version comes only from the tag.
- **Other crates,** such as `smartcoaster-core`, are not released by themselves. Their versions mean nothing and are not
  raised.

### The suffix

A version field holds the three numbers, then a suffix of up to 5 characters without the `-`. A full release has
none. In `Cargo.toml`, only `dev`, `alpha`, `beta` and `rc1` to `rc999` are allowed. Any other text after the
numbers now stops the build. Until now it was left out.

**In the messages.** `HelloResp` and `ReadyToDownload` gain a fourth, optional item in the version: a CBOR text.

| Version | Bytes in the message |
|---|---|
| 2026.2.0 | `83 1907ea 02 00`, as today |
| 2026.1.999-dev | `84 1907ea 01 1903e7 63 646576` |

- A full release sends exactly the bytes that it would send today.
- A message grows by at most 6 bytes, and still fits every buffer.
- **Old and new parts work together.** Released bootloaders and tools skip an item that they do not know. This was tried
  with the message code of v0.3.0 and v2026.1.0: both read messages with `alpha` and `dev`, and got the right
  numbers. A new part reads a version without a suffix as having none.

**In the firmware image.** The version block grows from 24 to 28 bytes. Its place, its text and its numbers stay
where they are.

| Bytes in the `.bin` file | Holds |
|---|---|
| 192 to 213 | The text and the three numbers, as in DR-0023 |
| 214 to 218 | The suffix, filled up with zeros |
| 219 | Zero |
| 220 onwards | The program |

This changes the layout that DR-0023 fixed. It is safe because no release has the block, and neither does any tool
or web page released so far. Tools built from `main` since DR-0023 still find the three numbers.

**In the bootloader.** The bootloader gets the same block, directly after its own vector table. That is at flash
address `0x100001C0`, or 448 bytes into its `.bin` file.

### How the About screen knows the versions

```mermaid
flowchart LR
    f["PACKAGE_VERSION<br/>file"] -- build --> app["Application"]
    c["Application's<br/>Cargo.toml"] -- build --> app
    b["Bootloader's block<br/>in flash"] -- "read at start-up" --> app
    app --> about["About screen"]
```

- **Package:** a new file, `PACKAGE_VERSION`, in the root of the repository holds only this version. The application is built
  with it. It says which package the application came from.
- **Application:** its own version, as today.
- **Bootloader:** an update does not replace the bootloader, so the one on the coaster can be older than the package. The
  application therefore reads the version from the bootloader that is really there. Released bootloaders have no
  block, so the screen says `unknown`.
- **Command-line tool and web page:** not on the screen, because they are not on the coaster.

An update still sends the application's own version, not the package version (BOOT-07).

### What changes

| Part | Change |
|---|---|
| `smartcoaster-messages` | `VersionNumber` holds a suffix. Reading from text, the messages and the version block support it |
| `PACKAGE_VERSION` | New file with the package version |
| Application, bootloader, command-line tool | New versions in their `Cargo.toml` |
| `smartcoaster-application` | Holds the package version, and reads the bootloader's from flash. Its program starts 4 bytes later |
| `smartcoaster-bootloader` | Holds the version block. `memory.x` puts it after the vector table. Its program starts 28 bytes later |
| `smartcoaster-core` | The About screen shows the versions. The test command `version` also gives the package and bootloader versions |
| Host session, web page module | No change of their own. They pass on the version that they find |
| `cargo xtask build` | Its check of the application's `.bin` file includes the suffix. The bootloader's file is checked too |
| `cargo xtask check-version` | New. Makes the checks below |
| `.github/workflows/rust.yml` | The `static` job runs it. The `release` job already waits for that job, and marks a version with a suffix as a pre-release |
| `docs/RELEASE_PROCESS.md` | New. The steps of a release, and each check |

`cargo xtask check-version` fails if:

1. the package version or that of a part has the wrong form. 999 as the last number must have `-dev`, and `-dev` must
   have 999
2. some of the four are development versions and others are not
3. the package has a release version whose tag is already on another commit. This shows that the development versions
   were forgotten
4. a part has the version that it had in the last full release, but a file in its crate, or in a crate of this
   repository that it uses, has changed since
5. it is given a tag, as CI does for `v*` tags, and the tag is not `v` followed by the package version, or that
   version is a development version

Check 4 does not see a change of an outside dependency in `Cargo.lock`. The release process has a step for a person to
look at that.

The first versions by these rules are package 2026.1.999-dev, application 0.3.999-dev, bootloader 0.4.999-dev and
command-line tool 0.3.999-dev.

## User interface

Only the About screen and the most detailed log of an update change. The LEDs and the web page stay as they are. All
pictures are drawn by the real screen code, the new ones with a trial version of this change. The versions, commits
and tags are examples.

**Now.** The left picture is the screen as it opens. The right one is after 22 redraws, when the long lines have
scrolled to the version:

![Now](../images/decisions/DR-0047-before.png)

**After.** Three new lines, `Pkg`, `App` and `Boot`, take the place of the line with the application's name and
version. The words are short so that every version fits without scrolling.

The screen has room for six of the seven lines, so the encoder moves the list by one line. Small arrows at the right edge
show which way it can move:

- An arrow that points down, beside the last row, means that there are lines below.
- An arrow that points up, beside the first row, means that there are lines above.
- The arrows have a column of their own, so a line now has room for 20 characters instead of 21.
- The list stops at each end. Today, turning further moves the lines off the screen one by one, and then starts again at
  the first. The arrows would not be right for that.

A full release, as it opens and after one step of the encoder:

![Full release, as it opens and moved down by one line](../images/decisions/DR-0047-release.png)

A development build, and a release candidate:

![Development build and release candidate](../images/decisions/DR-0047-after.png)

A new application on a coaster with a bootloader of v2026.1.0 or earlier:

![Bootloader version unknown](../images/decisions/DR-0047-old-bootloader.png)

The most detailed log of an update shows the versions too. This example sends a development build of the application
to a coaster with the bootloader of a full release. The lines are shortened.

```text
now:   HelloResp { mode: Bootloader, version: VersionNumber { major: 0, minor: 4, patch: 0 } }
       ReadyToDownload { image_size_bytes: ..., version: VersionNumber { major: 0, minor: 3, patch: 1 }, hash: ... }

after: HelloResp { mode: Bootloader, version: VersionNumber { major: 0, minor: 5, patch: 0, suffix: "" } }
       ReadyToDownload { ..., version: VersionNumber { major: 0, minor: 4, patch: 999, suffix: "dev" }, hash: ... }
```

## Why this option

- The package version on the coaster is the number on the release page.
- A part's version changes only when the part does. The About screen shows whether a coaster has the latest bootloader.
- A release, a release candidate and a development build differ everywhere, including in an update.
- CI notices a version that is wrong or forgotten.

## Alternatives considered

The tables above give the alternatives for each choice. These are for the suffix, and for doing nothing:

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | Development builds look like releases, and OI-0016 stays open |
| Always send the suffix, empty for a full release | One form | Every message grows. A full release would no longer send the same bytes as today |
| Send the suffix as a number for its kind, such as 1 for `alpha` | Smaller | Every new kind needs a change on both sides. Text can be read in a log |
| Show the bootloader version that belongs to the package | No need to read it from flash | Wrong on every coaster that keeps an older bootloader, which is most of them |
| Let the bootloader pass its version to the application in RAM | No fixed place in flash | More complicated, and released bootloaders do not do it either |
| Leave the list going round, with both arrows always shown | Turning one way reaches every line | The arrows would say nothing about where the list is, and most positions would show a nearly empty screen |
| Use longer words on the About screen, such as `Package` | Easier to read | `Package 2026.1.999-dev` is one character too long for the screen |
| Use only the 2 spare bytes of the version block | The block keeps its size | Too small for 5 characters |

## Consequences

- The bootloader gains 28 bytes of flash. The place and layout of its block are then fixed, because later applications look
  for it there.
- The list on the About screen no longer goes back to the start after the last line.
- The About screen no longer shows the text `smartcoaster-application`.
- A release holds four version numbers. The release notes must list them.
- Changing shared code, such as `smartcoaster-messages`, means a new version for each part that uses it.
- After each release, other pull requests fail the check until the development versions are merged.
- The message format gains one optional item, and the version block gets a new layout. Both are then fixed.
- Stored data does not change. There is no new dependency.

## Benefits

- Any build can be recognised, on the coaster and in the log of an update.
- A user can see which bootloader is installed.
- A later bootloader could compare versions, because they sort correctly.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A released bootloader refuses a version with a suffix | Very unlikely, serious | Tried with the released message code, as described above. A test keeps a copy of the released format and reads new messages with it |
| The change to the bootloader's `memory.x` stops it from starting | Unlikely, serious | Tried in a build that was not kept: the block was at the right place and the size was within the limit. The smoke job on the bench runs the new bootloader. OI-0011 already requires a whole update over USB before a bootloader is released |
| The change to the application's `memory.x` stops it from starting | Unlikely, serious | The smoke job on the bench runs firmware built from this change on a real coaster |
| Someone takes 2026.1.999 for a real release | Unlikely, minor | The About screen also shows `-dev`. The release process explains 999 |
| Check 4 asks for a new version after a change that does not matter, such as a comment | Likely, minor | Raise it anyway. A version that is raised too often does no harm |
| The check cannot see the tags in CI, and so passes | Unlikely, minor | CI fetches the tags first, and that step fails if it cannot |

## Verification

These tests are written first, and seen to fail.

| Test | Requirement |
|---|---|
| **UT-MSG:** versions with each suffix are read from text. Text with any other suffix is refused | BOOT-07 |
| **UT-MSG:** the exact bytes of both messages with and without a suffix. A copy of the released format reads the new messages, and the new code reads the released ones | BOOT-07 |
| **UT-MSG:** the version block has exactly the bytes above, and is found in an image with its suffix | BOOT-07 |
| **UI-SET:** the About screen shows the three versions, a suffix, and `unknown` for the bootloader. All seven lines can be reached. Each arrow is there only when the list can move that way, and the list stops at each end. New reference images | SET-12 |
| **SIM-CLI:** the `version` command gives the three versions | SET-12 |
| **UT-HOST, XFR:** the suffix of the image and of the bootloader arrive at the other side in a whole transfer. Transfers with a released bootloader's version still work | BOOT-07 |
| **ST-2:** the check of the `.bin` files refuses another suffix, and a bootloader without its version | BOOT-07 |
| **ST-7:** unit tests in `xtask` cover each reason to fail above, and correct development, candidate and full release versions | SYS-13 |
| **ST-7:** the command run on this repository, with no tag, the right tag and a wrong tag | SYS-13 |

**On a coaster:** the bench's smoke job with the final application and bootloader, and a look at the About screen
with the new bootloader and with the one of v2026.1.0.

**Not tested:**

- A real release tag, because pushing one makes a draft release. The first release will show it, and the pre-release mark.
- That the real bootloader sends its suffix, because it builds only for the RP2040. RT-04 covers it when the on-target
  tests exist.

## Changes to grounding documents

Applied after approval. OI-0016 is closed in the same change. OI-0009 stays open for the
monitoring layouts, and its text will say that the About screen no longer relies on wrapping.

````diff
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
-| SET-12 | The About screen shall show the version, commit, release tag, licence and repository address. | Implemented | `settings_screens/about.rs` |
+| SET-12 | The About screen shall show the version of the package, of the application and of the installed bootloader, and the commit, release tag, licence and repository address. | Implemented | `settings_screens/about.rs`. The version of bootloaders up to release v2026.1.0 is not known. |
-| BOOT-07 | The bootloader and host shall exchange real version numbers: the bootloader its own, and the host that of the firmware image. | Implemented | Bootloaders and images up to release v2026.1.0 give 0.0.0, which means "not known". |
+| BOOT-07 | The bootloader and host shall exchange real version numbers, with any suffix such as `dev` or `rc1`: the bootloader its own, and the host that of the firmware image. | Implemented | Bootloaders and images up to release v2026.1.0 give 0.0.0, which means "not known". |
-| SYS-06 | A `v*` tag shall create a draft release, and a `web-interface-v*` tag shall publish the web page. | Implemented | `rust.yml` |
+| SYS-06 | A `v*` tag shall create a draft release, marked as a pre-release if the version has a suffix, and a `web-interface-v*` tag shall publish the web page. | Implemented | `rust.yml` |
@@ after SYS-12 @@
+| SYS-13 | A firmware release shall have a package version that is the same as its tag. The application, bootloader and command-line tool shall each have a version of their own, and a new one in a release if they have changed. Development builds shall have a version that no release has. | Implemented | `cargo xtask check-version`, `rust.yml`. [Release process](RELEASE_PROCESS.md) |
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ 8.4 Message format @@
-| `HelloResp` | Device to host | General 1 | Mode, version | 13 to 19 |
+| `HelloResp` | Device to host | General 1 | Mode, version | 13 to 25 |
@@
-  that does not hold its version. Neither side acts on the version it receives.
+  that does not hold its version. Neither side acts on the version it receives. After the three numbers comes a suffix of
+  up to 5 characters, such as `dev` or `rc1`. A full release leaves it out, and released bootloaders and tools ignore it.
@@
-The host finds the image's version in a block of 24 bytes that `memory.x` puts directly after the vector table, 192 bytes
-from the start of the image. It holds the text `SmartCoaster ver`, then major, minor and patch as two bytes each, lowest
-byte first, then two zero bytes. Its place and layout must not change, because tools in use look for it there.
+The host finds the image's version in a block of 28 bytes that `memory.x` puts directly after the vector table, 192 bytes
+from the start of the image. It holds the text `SmartCoaster ver`, then major, minor and patch as two bytes each, lowest
+byte first, then the suffix in five bytes, filled up with zeros, then a zero byte. Its place and layout must not change,
+because tools in use look for it there. The bootloader holds the same block after its own vector table, at `0x100001C0`. The
+application reads it for the About screen.
@@ 9. Build and release @@
-requirement that is built has a test.
+requirement that is built has a test. `cargo xtask check-version` checks the versions of the released parts.
+[RELEASE_PROCESS.md](RELEASE_PROCESS.md) describes the versions, and how to make a release.
@@ 9, last paragraph @@
-The application records its version, git commit and tag at build time with the `built` crate, for the About screen.
+The application records its version, git commit and tag at build time with the `built` crate, and the package version from
+`PACKAGE_VERSION`, for the About screen.
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ 3.1 @@
-| ST-2 | Build bootloader, application (release and `test-cli`), command-line tool on three systems, and WASM | A build fails, or the application's `.bin` file does not hold its version |
+| ST-2 | Build bootloader, application (release and `test-cli`), command-line tool on three systems, and WASM | A build fails, or the `.bin` file of the application or bootloader does not hold its version |
+| ST-7 | Versions: `cargo xtask check-version` | A version has the wrong form, one is used again after its release or after the part changed, or a release tag and the package version differ |
@@ 4.2 @@
-| `version` | Version, commit, build type, PCB revision |
+| `version` | Versions of the application, package and bootloader, commit, build type, PCB revision |
@@ 7.2 @@
-| RT-01 | Identity | SHA-256 of each file matches the build job; the About screen shows the release version and commit |
+| RT-01 | Identity | SHA-256 of each file matches the build job; the About screen shows the package version, the versions of the application and bootloader, and the commit |
@@ 8.1 @@
-| `static` | ST-1, ST-4 to ST-6 | Every pull request, push to `main` and tag | 5 min |
+| `static` | ST-1, ST-4 to ST-7 | Every pull request, push to `main` and tag | 5 min |
@@ 8.2 @@
-1. Push the `v*` tag. CI builds and tests, then creates the draft release.
+1. Set the versions and push the `v*` tag, as the [release process](RELEASE_PROCESS.md) says. CI builds and tests, then
+   creates the draft release.
@@ 9 @@
+| SYS-13 | ST-7 | RT-01 |
--- a/docs/UI_SPECIFICATION.md
+++ b/docs/UI_SPECIFICATION.md
@@ 7.6 About, with a new picture @@
-Shows the package name and version, commit, release tag, licence and repository address (SET-12). A `+` after the
-commit means the firmware was built with uncommitted changes. If there is no release tag, `No tag` is shown.
+Shows these lines (SET-12):
+
+| Line | Shows |
+|---|---|
+| `Pkg` | The version of the release that the application came from |
+| `App` | The application's own version |
+| `Boot` | The version of the bootloader on the coaster. `unknown` for one from release v2026.1.0 or earlier |
+| `Commit` | The commit. A `+` after it means the firmware was built with uncommitted changes |
+| `Tag` | The release tag, or `No tag` |
+| `License`, `Repository` | The licence and repository address |
+
+A version that ends in `.999-dev` is a development build, made after the release that the first two numbers name. One that
+ends in `-alpha`, `-beta` or `-rc` and a number came before the full release.
@@ 7.6, last paragraph @@
-Lines that are too long scroll left by one character at each redraw, then start again. Turning the encoder moves the list
-up or down by one line; turning back stops at the first line. Press to leave.
+Lines that are too long scroll left by one character at each redraw, then start again. Turning the encoder moves the list
+up or down by one line, and it stops at each end. An arrow at the right edge points down beside the last row if there are
+lines below, and up beside the first row if there are lines above. Press to leave.
--- a/AGENTS.md
+++ b/AGENTS.md
@@ Grounding documents, table @@
+| [docs/RELEASE_PROCESS.md](docs/RELEASE_PROCESS.md) | How versions work, how to make a release, and what is checked |
@@ Working in the code, table of commands @@
+| Check the versions | `cargo xtask check-version` |
@@ Working in the code, list @@
+- **Versions:** change the version of the package, application, bootloader or command-line tool only when the developer
+  asks for a release, or for the development versions after one. Follow the release process. That needs no decision record of its own.
````

### The new release process document

`docs/RELEASE_PROCESS.md`:

````markdown
# Release process

How to make a firmware release or publish the web page, and what is checked on the way.
[DR-0047](decisions/DR-0047-version-numbering.md) has the reasons.

## Versions

| Version of | Is in | Example of a release | Example of development after it |
|---|---|---|---|
| Package: the release as a whole | `PACKAGE_VERSION` | 2026.2.0, with tag `v2026.2.0` | 2026.2.999-dev |
| Application | `smartcoaster-application/Cargo.toml` | 0.4.0 | 0.4.999-dev |
| Bootloader | `smartcoaster-bootloader/Cargo.toml` | 0.5.0 | 0.5.999-dev |
| Command-line tool | `firmware-loader-cli/Cargo.toml` | 0.3.1 | 0.3.999-dev |
| Web page | Its tag only | Tag `web-interface-v2026.2.0` | None |

- The package version is year, release in that year, fix.
- 999 as the last number, with `-dev`, means development. No release has it.
- A release before the final one ends in `-alpha`, `-beta`, or `-rc` and a number from 1 to 999.
- The About screen shows the package, application and bootloader versions. An update sends the application's.
- The versions of the other crates are not used.

## Make a firmware release

1. **Choose the versions.**
   - The package always gets a new one.
   - The application, bootloader and command-line tool each get a new one if they, or a crate that they use, changed
     since the last full release. Look at `Cargo.lock` for changed dependencies too, because no check does. If
     nothing changed, use the version from that release.
2. **Merge a pull request** that sets the four versions and updates `Cargo.lock`.
3. **Push the tag** for that commit on `main`: `v` and the package version. CI makes a draft release.
4. **Complete the release notes.** List the four versions, and say whether the bootloader changed.
5. **Test the files on a coaster and publish,** as section 8.2 of the [verification plan](VERIFICATION_PLAN.md) says.
   The parts of it that are marked as Planned in [REQUIREMENTS.md](REQUIREMENTS.md) do not exist yet.
6. **Merge a pull request** that sets the development versions, soon after step 3. They follow the last full release,
   also after an alpha, beta or release candidate. Until then, `check-version` fails for other pull requests.
7. **Publish the web page** after a full release, so that it offers the new firmware.

## Publish the web page

Push a tag such as `web-interface-v2026.2.0` on `main`. The page takes its version from the tag, and includes the
application from the latest full release.

## What is checked

| When | Check | If it fails |
|---|---|---|
| Every pull request, push to `main` and tag | `cargo xtask check-version`: the four versions have the right form, and are all for development or all for release | Correct the versions |
| Same | It also checks that the package version was not released from another commit | Merge the development versions |
| Same | It also checks that a part with the version of the last full release has not changed since | Raise its version |
| Same | `cargo xtask build`: the `.bin` files of the application and bootloader hold their versions | Correct the build |
| Same | All the other CI jobs (verification plan, section 8.1) | Correct the fault |
| `v*` tag | The tag is `v` and the package version, which is not for development | No release is made. Delete the tag, correct the version, and tag again |
| `v*` tag | All the CI jobs have passed | No release is made |
| Draft release | The on-target tests and manual checks (verification plan, section 8.2) | Do not publish. Correct the fault, and release with a new version |
| `web-interface-v*` tag | The tests of the built page | The page is not published |

Never use a package version again once it has a draft release. A part that must be corrected also gets a new version.
````
