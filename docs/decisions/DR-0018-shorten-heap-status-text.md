# DR-0018: Shorten the heap status text so that it fits the display

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Requirements** | SYS-03. Its status does not change |
| **Related** | Issue [#19](https://github.com/paulhampson/smart-coaster-fw/issues/19). Verification plan, test UI-SET and section 8.3. Follows [DR-0010](DR-0010-display-recorder-and-golden-images.md) |

## Context

The heap status screen cuts off the last letter of a line such as `Heap Free: 14852 bytes`. The line has 22 characters,
each 6 pixels wide, so it needs 132 pixels. The display is 128 pixels wide, which is 21 characters.

The heap is 16,384 bytes, so a value has at most 5 digits. A 5-digit value can appear on either line.

## Decision

Leave out the word `Heap` on both lines. Font, positions and the rest of the screen stay the same.

| Now | After | Longest line after |
|---|---|---|
| `Heap Used: 1532 bytes` | `Used: 1532 bytes` | 17 characters, 102 pixels |
| `Heap Free: 14852 bytes` | `Free: 14852 bytes` | 17 characters, 102 pixels |

Both pictures come from the screen code, run on a computer.

| Screen now | Screen after |
|---|---|
| ![Heap status now, with the last letter cut off](../images/decisions/DR-0018-before.png) | ![Heap status after, with all the text visible](../images/decisions/DR-0018-after.png) |

## Why this option

It is the fix that the issue suggests. It keeps the unit in full, and leaves room for 4 more characters.
The screen is only opened from the menu item `Heap Status`, so it is clear what the numbers are about.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | The text stays cut off |
| Shorten the unit: `Heap Free: 14852 B` | Keeps the word `Heap`. 18 characters, so it fits | `B` is less clear than `bytes` |
| Remove the space: `Heap Free:14852 bytes` | Smallest change | Exactly 21 characters, so it only just fits. Harder to read |
| Use a narrower font | Keeps all the words | Smaller text than on similar screens |
| Add a `Heap Status` title and shorten the lines | The screen explains itself | A new layout, which is more than the bug needs |

## Consequences

- `heap_status.rs` in `smartcoaster-core` has two shorter texts.
- The reference image `heap-status.png` changes, and so does the picture in section 7.5 of the UI specification.
- Stored data, the menu, the update protocol and the host tools do not change.

## Benefits

- All the text on the screen can be read.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The screen no longer says `Heap` | Certain, minor | The menu item that opens it does |
| A much larger heap needs more digits | Unlikely, minor | Up to 9 digits fit |

## Verification

- `heap_status_fits_the_display` in `smartcoaster-core/tests/screen_bugs.rs` (SYS-03) already reproduces the bug, and is
  marked as an expected failure. The mark is removed first, and the test is seen to fail. It then passes with the fix.
- That test has 5 digits only on the `Free` line. It is extended to have 5 digits on the `Used` line too.
- The reference image test for the settings screens is seen to fail with the new text. The image is then updated and
  looked at.

## Changes to grounding documents

None. In the UI specification, only the picture in section 7.5 changes.
