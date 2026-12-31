# DR-0058: Show a tag on the About screen only if it is the release tag of the built commit

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-31 |
| **Approved by** | Paul Hampson, 2026-12-31 |
| **Requirements** | SET-12. Its text and status do not change |
| **Related** | Issue [#109](https://github.com/paulhampson/smart-coaster-fw/issues/109). Builds on [DR-0047](DR-0047-version-numbering.md), which says that the release tag is `v` and the package version |

## Context

The `Tag` line of the About screen is to show the release tag, or `No tag`. In a build from a commit without a tag, it
shows the nearest earlier tag, the number of commits since then and the commit. That tag can be one of the web page. A
build of commit e38d5d4 shows `web-interface-v2026.1.1-59-ge38d5d4`.

There are two causes:

1. **The wrong question.** The `built` crate describes the commit as `git describe --tags` does, which looks back for an
   earlier tag. The screen shows `No tag` only if none is found at all. If a commit has several tags, `built` gives only
   one of them, and it need not be the release tag. The commit of release v2026.1.0 also has a web page tag.
2. **Old details.** Cargo runs the application's build script again only if a file in `smartcoaster-application`
   changed. In a trial, a tagged commit was built, then another commit changed only `smartcoaster-core`. The second build
   still had the tag, and the commit, of the first one.

CI builds a release from a fresh copy with only the release tag, so releases are not affected.

## Decision

The build records all the tags that are on the built commit itself. The About screen shows the one that is `v` and the
package version, and `No tag` if there is none.

```mermaid
flowchart LR
    git["git tag --points-at HEAD"] --> script["Build script of<br/>the application"]
    script -- "all tags on the commit" --> about{"Is one of them<br/>v + package version?"}
    about -- yes --> tag["Tag: v2026.2.0"]
    about -- no --> none["No tag"]
```

- `BuildInfo::git_version` is replaced by `git_tags`: the names of the tags on the commit, with spaces between them.
  `None` means that they are not known, because the build had no git details. The line then stays empty, as now.
- The code that runs git is in a file of its own, `smartcoaster-application/git_tags.rs`. The build script uses it, and
  so does a test that runs on a computer, because the application itself builds only for the RP2040.
- The build script also runs again after each commit, checkout and change to a tag. It tells Cargo to watch git's `HEAD`,
  its log, and the tags, as well as the application's own folder.

## User interface

The pictures come from the screen code, run on a computer. Only the `Tag` line changes.

| Build | Now | After |
|---|---|---|
| Commit without a release tag | ![The Tag line starts with part of "Tag: web-interface-v2026.1.1"](../images/decisions/DR-0058-now-start.png) ![Later, it has scrolled to "v2026.1.1-59-ge38d5d"](../images/decisions/DR-0058-now-end.png) | ![The line is "No tag"](../images/decisions/DR-0058-after.png) |
| Commit with its release tag | `Tag: v2026.2.0` | The same |
| Without git details | Empty line | The same |

## Why this option

- The package version already says which release tag is the right one, so the screen does not have to choose between
  several tags.
- The choice is made in `smartcoaster-core`, where tests run on a computer.
- It needs no new dependency.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | Development builds name a release that they are not |
| Show the text from `built` only if it is `v` and the package version | Smallest change. The build stays as it is | `built` may give the web page tag of a commit that also has the release tag. The details can still be old |
| Accept any tag that starts with `v` | Also shows a tag that does not match the package version | CI refuses to release such a tag. If there are two, one must be chosen |
| Use the `git2` crate in the build script | Does not need the `git` program | A new direct dependency, and more code |
| Run the build script on every build | The commit and the `+` are always right | Every build compiles and links the application again, also when nothing changed |
| Leave the second cause for later | Smaller change | The line could still show a tag that is not on the built commit |

## Consequences

- `about.rs`, the application's `build.rs` and `main.rs`, and the tests that make a `BuildInfo` change.
- The commit on the About screen is also right after a commit that changed only other crates.
- The next build after a commit, checkout or new tag compiles and links the application again.
- Building needs the `git` program for the tag. `cargo xtask check-version` already uses it.
- Stored data, the update protocol, the host tools and dependencies do not change.

## Benefits

- The `Tag` line shows whether a build is of a released commit.
- It cannot show a web page tag.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The `git` program is missing or fails, so a tagged build has an empty `Tag` line | Unlikely, and minor. CI has it | The line is empty and not `No tag`, so it does not claim anything |
| A commit has a `v` tag that does not match its package version, and shows `No tag` | Unlikely. CI makes no release from it | None. It is not a release tag |
| The `+` for uncommitted changes can still be missing, if the build script last ran before a change in another crate | Likely in development, as now. Minor | Not part of this change |

## Verification

Written first, and seen to fail:

- UI-SET (SET-12), in `about_screen.rs`: the line is `No tag` for a commit after an earlier tag, for one with only a web
  page tag, and for one with the tag of another version. It shows the release tag if the commit also has a web page tag.
- Same: a test makes a small git repository, asks `git_tags.rs` for the tags, and checks the screen on a tagged commit,
  on one with both kinds of tag, and on the commit after them.

No automatic test covers when Cargo runs the build script again. It is tried by hand: build a commit with a trial tag,
then a commit that changes only another crate, then add and delete a tag, and read the details in each build.

On a coaster: a build of an untagged commit, in a copy that has all the tags, shows `No tag`.

## Changes to grounding documents

None to the requirements or the verification plan.

[UI_SPECIFICATION.md](../UI_SPECIFICATION.md), section 7.6:

```diff
-| `Tag` | The release tag, or `No tag` |
+| `Tag` | The release tag, if the commit has the one for its package version, or `No tag`. Empty if the build had no git details |
```

[ARCHITECTURE.md](../ARCHITECTURE.md), section 9:

```diff
-The application records its version, git commit and tag at build time with the `built` crate, and the package version from
-`PACKAGE_VERSION`, for the About screen.
+For the About screen, the application records its version and git commit at build time with the `built` crate, the tags
+on that commit with `git`, and the package version from `PACKAGE_VERSION`. The screen shows a tag only if it is the
+release tag of that package version.
```
