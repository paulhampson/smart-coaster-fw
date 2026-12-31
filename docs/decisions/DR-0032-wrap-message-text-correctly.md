# DR-0032: Wrap message text without losing characters, and centre it exactly

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-31 |
| **Approved by** | *Name and date, once approved* |
| **Requirements** | None change. The tests that show the bug on screens check WGH-02, SET-10 and BOOT-02 |
| **Related** | Fixes [#32](https://github.com/paulhampson/smart-coaster-fw/issues/32). Tests from [DR-0007](DR-0007-unit-tests-in-ci.md) and [DR-0010](DR-0010-display-recorder-and-golden-images.md) |

## Context

`add_newlines_to_string` in `smartcoaster-shared-utils` wraps the text of message screens. The application and the
bootloader both use it. It has these faults:

- **Text is off centre.** Each line ends with a space that is not seen, so centred text is 3 pixels too far left. This
  is the only fault that users see today.
- **Hyphen past the edge.** A word longer than the line is split at the full width, and the hyphen is added after that.
- **Joined words.** The word after a split word has no space before it.
- **Panics.** Text that does not fit the result stops the coaster. So can a long word with accented letters.

No message in the firmware today has a word longer than a line, accented letters, or too much text.

## Decision

Rewrite the wrapping loop, and keep the function's name, parameters and result.

- **Spaces:** put a space only between two words on the same line, never at the end of a line.
- **Long words:** leave room for the hyphen. `abcdefghij kl` at 4 characters becomes `abc-`, `def-`, `ghij`, `kl`.
- **Width:** count characters, not bytes, and split only between characters.
- **Too much text:** keep the characters that fit and leave out the rest. Message screens have room for 100 characters.

Lines break at the same words as now, unless a word is longer than a line.

## User interface

On every screen below, the message moves 3 pixels to the right. Nothing else changes: words, line breaks, height, icons,
buttons and the status bar stay the same. LEDs, the web page and the command-line tool do not change.

The pictures come from the real screen code, run on a computer with a trial of this change. "Now" is on the left.

**Start-up, error and calibration screens**

![Start-up, error and calibration screens, now and after](../images/decisions/DR-0032-messages.png)

**Monitoring: waiting, and scale error**

![Waiting and scale error screens, now and after](../images/decisions/DR-0032-monitoring.png)

**Confirmation**

![Confirmation screen with No and Yes highlighted, now and after](../images/decisions/DR-0032-confirmation.png)

**Bootloader**

![All bootloader screens, now and after](../images/decisions/DR-0032-bootloader.png)

The heap status screen also uses this function, but its text is aligned to the left, so it looks the same.

## Why this option

- One change in one function corrects every screen.
- A message that is cut short is better than a coaster that stops, most of all in the bootloader or on an error screen.
- The screens that call the function do not need to change.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No change | Text stays off centre, and a future message could stop the coaster |
| Only remove the space at the end of each line | Smallest change. Corrects all that users see today | The other faults stay, ready for the next long message |
| Return an error when the text does not fit | The caller knows about it | Every screen would need to handle it, and has nothing better to do than show the text that fits |
| End a cut text with `...` | The reader can see that text is missing | More code in the bootloader, for a case that no message reaches |
| Use a text layout crate such as `embedded-text` | Wrapping is done by others | A new dependency and more flash, for about 40 lines of code |

## Consequences

- `screen_text.rs` changes. The screens that use it do not.
- 19 reference images change, and 14 pictures in the UI specification.
- The bootloader's screens change only on coasters that get a new bootloader. Coasters in use keep their old one, so its
  messages stay 3 pixels to the left. Updates work as before.
- No change to stored data, the update protocol, the host tools or dependencies.

## Benefits

- Messages are centred, and a full line of 21 characters is drawn completely.
- No message text can cause a panic in this function.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A long message is cut without anyone noticing | Unlikely, minor | The longest message today has 66 characters. Every message has a reference image, where a cut would show |
| The bootloader gets a new fault, and coasters keep their bootloader | Unlikely, serious | Every bootloader message has a reference image. Random text is tested too. Released coasters are not affected |

## Verification

Ten tests already reproduce the bug and are marked as expected failures: seven in
`smartcoaster-shared-utils/tests/screen_text.rs`, and three in `smartcoaster-core/tests/screen_bugs.rs` (WGH-02, SET-10
and BOOT-02). The marks are removed first, and the tests are seen to fail. They then pass with the fix.

These are added or made stricter, and are also seen to fail first:

- No line has a space at its end. The tests now remove that space before they compare, and will stop doing so.
- Text that is too long keeps all the characters that fit.
- Accented words are split between characters, and keep every letter.
- Random words, some longer than the line, keep all their characters and never pass the edge.

The reference images are seen to fail, then updated and looked at. Both firmware images are built and their size is
checked.

## Changes to grounding documents

- **Requirements, architecture and verification plan:** none.
- **UI specification:** no text changes. These 14 pictures are replaced, with the message 3 pixels further right:
  `startup`, `error`, `cal-1` to `cal-4`, `confirm`, `mon-waiting`, `mon-error` and `boot-1` to `boot-5`.
