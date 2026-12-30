# DR-0019: Update the menu library, and open the settings at the first item

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Requirements** | SET-04 and SET-05 become Implemented. The note on SYS-07 changes, and it stays Planned |
| **Related** | Fixes [#37](https://github.com/paulhampson/smart-coaster-fw/issues/37). Menu library [#1](https://github.com/paulhampson/simple-embedded-graphics-menu/issues/1), [#3](https://github.com/paulhampson/simple-embedded-graphics-menu/issues/3), [#4](https://github.com/paulhampson/simple-embedded-graphics-menu/issues/4) and [#5](https://github.com/paulhampson/simple-embedded-graphics-menu/issues/5). Follows [DR-0010](DR-0010-display-recorder-and-golden-images.md) and [DR-0015](DR-0015-simulated-coaster-and-system-tests.md) |

## Context

The settings menu has two known faults:

- **SET-04:** next to a section heading, a turn can do nothing, and a press on the highlighted item can be ignored (#37).
- **SET-05:** the menu opens where the user left it, which is on *Exit*.

Both come from `simple-embedded-graphics-menu`, the developer's own library. `Cargo.lock` holds it at `ebe56ca`. Its
latest `main` is `dc0448f`, which fixes the first fault and adds `Menu::reset` for the second. It includes
[pull request #29](https://github.com/paulhampson/simple-embedded-graphics-menu/pull/29), which has merged.

The update also changes how the menu looks and moves, so it needs approval.

## Decision

Update the library to `dc0448f`, and call `Menu::reset` when the settings are opened from the monitoring screen.

**What the user will notice:**

| | Today | After |
|---|---|---|
| Opening the settings | On *Exit*, if the user left that way | On *Drink Monitoring*, the first item |
| Turning past a heading | Some turns do nothing | Every turn moves the highlight |
| Pressing the highlighted item | Can be ignored next to a heading | Always works |
| *Back* from a submenu | Highlights *Drink Monitoring* | Highlights the submenu that was open |
| End of a long page | The last items move up and leave empty rows | The page stays full, and the highlight moves down |
| Return from a screen such as *Target* | Highlight stays on *Target* | The same |

**How it will look.** These are real screens. "Today" is from the reference images, and "Proposed" was drawn by a trial of
the change. The first picture shows where the highlight is on opening the settings, and after *Back*:

![Today and proposed: opening the settings, and Back](../images/decisions/DR-0019-open-and-back.png)

The second shows every screen that is drawn differently. Each label names the page and its highlighted item:

![Today and proposed: the end of each page](../images/decisions/DR-0019-page-ends.png)

The headings, text, fonts and order of the items do not change.

**When to reset.** The display manager resets the menu when the state changes from Monitoring to Settings. A return from
any other screen does not reset it.

```mermaid
stateDiagram-v2
    Monitoring --> Settings: press. Reset to the first item
    Settings --> Monitoring: Exit
    Settings --> Other: Target, About, Calibration...
    Other --> Settings: done. Highlight stays
```

**Reference images.** Eight images in `smartcoaster-core/tests/golden/menu` change, all because the end of a page now
stays full: `settings-about`, `settings-exit`, `drink-daily-target-time`, `drink-clear-logged-data`, `drink-back`,
`device-test-mode`, `device-heap-status` and `device-back`. A trial showed no other change. The
pictures in the UI specification stay correct.

**Workarounds.** The firmware has none. The tests have three, which go: an extra turn in `golden_menu.rs`, the marks for
#37 in `screen_bugs.rs`, and the simulated coaster's test helper, which copies the faults.

## Why this option

- The faults are in the library, and it has already fixed and tested them.
- Resetting on opening gives the right result however the settings were closed. The developer's notes list closing them
  after a time without input, and that would then need no further change.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No visible change | Both faults stay |
| Reset when *Exit* is pressed | One line, in the menu itself | Any later way to close the settings would have to remember it. The first item could also show for an instant before the screen changes |
| Build a new menu each time the settings open | Also reads the stored values again | Uses the heap and reads flash on each opening. `reset` does what is needed |
| Name the exact revision in `Cargo.toml` | An update could not happen by accident | `Cargo.lock` already holds it, and builds use that. It can be done later on its own |
| Mark SYS-07 as Implemented | One less open requirement | It asks for a builder. The library handles the headings, but its own list still has the builder to do |

## Consequences

- `Cargo.lock` changes in one line. The library has the same dependencies as before. `smartcoaster-application/Cargo.lock`
  is not used by the build, because the workspace has its own. Its entry is changed too, so that the two agree.
- No stored data, message or setting changes. The bootloader does not use the library.
- [UI_SPECIFICATION.md](../UI_SPECIFICATION.md), section 6.2, gets the new behaviour of scrolling, *Back* and opening.
- #37 is closed when this is merged.

## Benefits

- The menu does what its highlight shows.
- The user always starts at the same place, so a known number of turns reaches an item.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A user who changes one setting often must turn further, because the menu no longer remembers its page | Possible, minor | This is what SET-05 asks for |
| Users who know the old scrolling find the new one odd | Unlikely, minor | The page shows more items at once |
| The library, which has one maintainer, has a new fault | Unlikely, moderate | It has tests for each fix. The reference images and the simulated coaster check it here |
| The firmware grows | Likely, minor | `cargo xtask size` checks it. The figures go in the pull request |

## Verification

Tests are written first, and seen to fail with the old library or without the reset.

| Test | Requirements | Suite |
|---|---|---|
| The first item of a page can be pressed, and so can an item after turning back over a heading. These exist, as expected failures | SET-04 | UI-MENU |
| In *Device & System*, every turn moves the highlight to another item, down, round and back up | SET-04 | UI-MENU |
| The settings open at the first item after *Exit*, and after being left inside a submenu | SET-05 | UI-MENU |
| After *Back*, the submenu is highlighted. After another screen, the item that opened it is | SET-04 | UI-MENU |
| On the simulated coaster, the settings open at the first item after *Exit*, with the real change of state | SET-05 | SIM-SET |
| Every page, item and option matches its reference image | SET-03 to SET-05 | UI-MENU |

All other tests, including the soak test, format, lint, both firmware builds, the size check and the coverage check are
run too. The test firmware is also run on the bench coaster. That shows that it starts and passes its tests, but does not
check the menu. Test HT-09, which will, does not exist yet.

## Changes to grounding documents

Applied after approval. ARCHITECTURE.md does not change.

````diff
diff --git a/docs/REQUIREMENTS.md b/docs/REQUIREMENTS.md
--- a/docs/REQUIREMENTS.md
+++ b/docs/REQUIREMENTS.md
@@ -93,2 +93,2 @@
-| SET-04 | Every turn of the encoder in a menu shall move the highlight to the next selectable item. | Partial | In Device & System, two clicks are needed before scrolling starts (TN), and scrolling up can stop on a section heading. See [menu library #1](https://github.com/paulhampson/simple-embedded-graphics-menu/issues/1) and [#3](https://github.com/paulhampson/simple-embedded-graphics-menu/issues/3). |
-| SET-05 | Opening the settings menu shall start at the first item. | Partial | TN: it returns to "Exit". |
+| SET-04 | Every turn of the encoder in a menu shall move the highlight to the next selectable item. | Implemented | `settings_menu/mod.rs`, menu library |
+| SET-05 | Opening the settings menu shall start at the first item. | Implemented | `CORE/hmi/display.rs` |
@@ -185 +185 @@
-| SYS-07 | The menu library shall provide a builder that handles menus starting with a section heading. | Planned | `simple-embedded-graphics-menu/TODO.md`. A workaround is in place. |
+| SYS-07 | The menu library shall provide a builder that handles menus starting with a section heading. | Planned | `simple-embedded-graphics-menu/TODO.md`. The library handles such menus, but has no builder. |
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -626 +626 @@
-| SET-05 | UI-MENU | HT-09 |
+| SET-05 | UI-MENU, SIM-SET | HT-09 |
````
