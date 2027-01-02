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
   - A part that changed after an alpha, beta or release candidate also gets a new one, such as `-rc2` after `-rc1`.
2. **Merge a pull request** that sets the four versions and updates `Cargo.lock`.
3. **Push the tag** for that commit on `main`: `v` and the package version. CI makes a draft release.
4. **Complete the release notes.** List the four versions, and say whether the bootloader changed.
5. **Test the files on a coaster and publish,** as section 8.2 of the [verification plan](VERIFICATION_PLAN.md) says.
   `cargo xtask on-target --release <folder> --previous <folder>` tests the downloaded files of the draft. The second
   folder has the four firmware files of release v2026.1.0, from which the update is tested.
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
| Same | It also checks that in a full release, no part has a version that ends in `-alpha`, `-beta` or `-rc` and a number | Give the part its final version |
| Same | It also checks that no version is behind the last full release | Raise the version |
| Same | It also checks that an alpha, beta or release candidate does not come after its full release, such as 2026.2.0-rc2 after 2026.2.0 | Raise the package version |
| Same | It also checks that the package version was not released from another commit | Merge the development versions |
| Same | It also checks that a part with the version of the last full release has not changed since | Raise its version |
| Same | It also checks that a part with the version that it had in an alpha, beta or release candidate has not changed since | Raise its version |
| Same | `cargo xtask build`: the `.bin` files of the application and bootloader hold their versions | Correct the build |
| Same | All the other CI jobs (verification plan, section 8.1) | Correct the fault |
| `v*` tag | The tag is `v` and the package version, which is not for development | No release is made. Delete the tag, correct the version, and tag again |
| `v*` tag | All the CI jobs have passed | No release is made |
| Draft release | The on-target tests and manual checks (verification plan, section 8.2) | Do not publish. Correct the fault, and release with a new version |
| `web-interface-v*` tag | The tests of the built page | The page is not published |

Never use a package version again once it has a draft release. A part that must be corrected also gets a new version.
