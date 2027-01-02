# DR-0075: Align the memory of the heap

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2027-01-02 |
| **Approved by** | Paul Hampson, 2027-01-02 |
| **Requirements** | SYS-03. Its status does not change |
| **Related** | Found by HT-17 of [DR-0069](DR-0069-screen-menu-and-settings-tests.md) while testing [DR-0071](DR-0071-wait-for-a-fresh-scale-reading.md). No new dependencies |

## Context

The heap has 16,384 bytes of memory, in an array of bytes. Such an array may start at any address. The allocator needs a
multiple of 4. If the array starts elsewhere, the allocator leaves out the first bytes and uses 16,380.

Where the array starts is up to the linker, and can change with any change to the firmware. The scale fix in DR-0071 does
not use the heap, but it moved the array:

| Build | The array starts at | Multiple of 4 | Size that the heap can use |
|---|---|---|---|
| Main, test image | `0x20001f50` | Yes | 16,384 |
| With DR-0071, test image | `0x20000a5a` | No | 16,380 |
| With DR-0071, release | `0x200009da` | No | 16,380 |

HT-17 compares the heap screen with the `mem` command of the test image, which always gives 16,384 as the size. So with
DR-0071 it failed on the test coaster on 2027-01-02, by 4 bytes. The firmware works correctly in both cases.

## Decision

The array is put in a type with an alignment of 8 bytes, in `smartcoaster-application/src/main.rs`. Then the heap always
has all 16,384 bytes.

It goes in the same pull request as DR-0071, because HT-17 cannot pass there without it.

## User interface

The layout does not change. The heap screen shows 4 bytes more as free, in builds where the array is not aligned. Both
pictures come from the screen code, run on a computer, with the numbers from the test coaster.

| Screen now | Screen after |
|---|---|
| ![Heap status now, with 13648 bytes free](../images/decisions/DR-0075-before.png) | ![Heap status after, with 13652 bytes free](../images/decisions/DR-0075-after.png) |

## Why this option

- It removes the cause. The size no longer depends on where the linker puts things.
- It changes one place, and HT-17 stays as strict as it is.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | HT-17 passes or fails by chance, with any change to the firmware |
| Let `mem` give the size that the allocator uses | The released firmware does not change | The size still changes by chance |
| Let HT-17 accept a few bytes of difference | Smallest change | It weakens the test to hide the cause |

## Consequences

- The linker can leave up to 7 bytes of RAM unused before the array.
- Stored data, the update protocol, the host tools and documents do not change.

## Benefits

- The heap has the same size in every build.
- HT-17 gives the same result in every build.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Other variables move in memory | Certain, harmless. This happens with every change | All on-target tests run on the final build |

## Verification

| Test | Requirement |
|---|---|
| HT-17, which exists. It failed on the test coaster without this change, and must pass with it | SYS-03 |
| The address of the array in the test image and the release is a multiple of 8. Looked up by hand | - |

No test on a computer can show this, because the array exists only in the firmware for the RP2040.

## Changes to grounding documents

None.
