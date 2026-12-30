# DR-0026: Show information messages in the web page log

| | |
|---|---|
| **Status** | Approved. The [amendment](#amendment-a-tick-box-for-debug-messages) is Proposed |
| **Date proposed** | 2026-12-30 |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Requirements** | HOST-03. Its status does not change |
| **Related** | Issue [#21](https://github.com/paulhampson/smart-coaster-fw/issues/21). Tests from [DR-0013](DR-0013-host-tool-tests.md) |

## Context

After an upload, the web page should tell the user to wait while the coaster installs the firmware and starts. The page has
a message for this, "Please wait for device to load firmware and boot", but it never appears.

Each log message has a level: `success`, `error`, `info` or `debug`. The `log()` function in `index.html` drops every `info`
and `debug` message. The message above is `info`, and so are eight others. Most of them say what the page is doing.

Showing every `info` message would cause a new problem. `Sent ... bytes` is `info` too, and is logged for every message to
the coaster. An image of 500 KB is sent in 2,000 chunks, so the log would get at least 2,000 of these lines.

## Decision

The log shows `info` messages, and hides only `debug` messages. Two `info` messages that help only a developer become
`debug`, so they stay hidden.

| Message | Level now | Level after | Shown after |
|---|---|---|---|
| `Fetching ... release binary...` | `info` | `info` | Yes |
| `Starting firmware upload immediately...` | `info` | `info` | Yes |
| `Initializing firmware loader session...` | `info` | `info` | Yes |
| `Firmware size: ... KB` | `info` | `info` | Yes |
| `Waiting for device response...` | `info` | `info` | Yes |
| `Please wait for device to load firmware and boot` | `info` | `info` | Yes |
| `Disconnecting from device...` | `info` | `info` | Yes |
| `Sent ... bytes` | `info` | `debug` | No |
| `Upload loop completed` | `info` | `debug` | No |

The words of the messages do not change. Information is blue, a colour that the page already defines for it.

## User interface

The log after installing the latest release. Both pictures are the real page in a browser, joined to a simulated coaster.
The second has the proposed change. Only the log differs.

**Now**

![The web page now. The log has eight green lines, and does not say to wait](../images/decisions/DR-0026-before.png)

**After**

![The web page after the change. The log also has seven blue lines, and one says to wait](../images/decisions/DR-0026-after.png)

The progress stops at 11/12 because of [#51](https://github.com/paulhampson/smart-coaster-fw/issues/51), which this change
leaves as it is.

## Why this option

- The user sees what to do after an upload, and what the page is doing before it.
- `info` then means what its name says, so a message added later as `info` is not lost.
- The log stays short, whatever the size of the firmware.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | Users are not told to wait, and may unplug the coaster too early |
| Make only the "Please wait" message a `success` | Smallest change. Adds one line to the log | Waiting is not a success. Other `info` messages stay hidden, and so would any added later |
| Show every `info` message | One-line change | Thousands of `Sent ... bytes` lines hide the useful ones. Each line redraws the whole log, so the page slows down |
| Add a switch to show more detail | Useful for finding faults | A new control, which is more than the bug needs |

## Consequences

- `log()` and the level of two messages change in `index.html`.
- The log has seven more lines after installing the latest release, and six more after installing a local file.
- The new page reaches users with the next `web-interface-v` tag.
- The firmware, the update protocol, stored data and the command-line tool do not change.

## Benefits

- Users are told to wait while the coaster installs the firmware.
- During a slow step, the log shows what the page is waiting for.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| Users find the longer log harder to read | Unlikely, minor | Blue separates information from green successes and red errors |
| A message added later as `info` inside the upload loop floods the log | Possible, minor | The new test fails if the log has a line for each chunk sent |

## Verification

A new WEB test, `HOST-03: the log says what to do after an upload`, is written first and seen to fail. It installs an image
of 12 chunks, and checks that:

- the log shows "Please wait for device to load firmware and boot" as information
- the log does not show `Sent ... bytes`

The second check passes today, because all information is hidden. To show that it can fail, it is also run once with `log()`
fixed and `Sent ... bytes` still `info`.

**Not tested:** a real coaster. The change affects only what the page shows.

## Changes to grounding documents

No change to the requirements, architecture or verification plan. One sentence changes in section 9.2 of the UI
specification. Applied after approval.

````diff
--- a/docs/UI_SPECIFICATION.md
+++ b/docs/UI_SPECIFICATION.md
@@ 9.2 Web page @@
-The log shows successes in green and errors in red, each with a time. Choosing Connect with no firmware loaded only
-adds an error to the log. An upload stops with an error after 120 s.
+The log shows successes in green, information in blue and errors in red, each with a time. After an upload, it tells the
+user to wait while the coaster installs the firmware and starts. Choosing Connect with no firmware loaded only adds an
+error to the log. An upload stops with an error after 120 s.
````

## Amendment: a tick box for debug messages

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-30 |
| **Approved by** | *Name and date, once approved* |

Paul Hampson asked for this when approving the decision above: a tick box on the page to show debug messages if wanted. It
replaces the "Add a switch to show more detail" row in the alternatives. The rest of the decision stays the same.

### Decision

A tick box, **Show debug messages**, sits between the "Log:" heading and the log.

- It is off each time the page opens.
- Debug messages are always added to the log, but hidden while the box is not ticked. Ticking it therefore also shows the
  debug messages from before, such as those of an upload that has just failed.
- Ticking or clearing the box works at any time, also during an upload, and scrolls the log to its end.
- Debug messages are grey, a colour that the page already defines for them.

Each chunk sent makes five debug messages, so a 500 KB image makes about 10,000. Today each new line redraws the whole log,
which is too slow for that. `log()` will instead add one element for each line, and scroll at most once each time the
screen is drawn. Messages are then added as plain text, not as HTML.

### User interface

The real page in a browser, joined to a simulated coaster, with the proposed change.

**Box not ticked,** as when the page opens. The log is the same as in the "After" picture above.

![The page with an empty tick box, Show debug messages, above the log](../images/decisions/DR-0026-debug-hidden.png)

**Box ticked**

![The page with the box ticked. Grey debug lines appear between the green and blue lines](../images/decisions/DR-0026-debug-shown.png)

### Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No new control | Debug messages could never be seen, although the page has them |
| Add debug messages only while the box is ticked | A shorter log in memory | After a failure, the user must tick the box and make it fail again |
| Remember the choice for the next visit | Saves a click for developers | Other users could be left with a flooded log. It needs stored data in the browser |

### Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A long log slows the upload, which stops after 120 s | Unlikely, moderate | Measured in a trial: adding 10,000 lines took no noticeable time while hidden, and about 1.5 s while shown |
| The words "debug messages" mean nothing to some users | Possible, minor | The box is off, and the page works the same without it |

### Verification

A new WEB test, `HOST-03: shows debug messages when asked`, is written first and seen to fail. It checks that:

- the box is not ticked at first, and the log shows no debug messages after an upload
- ticking the box shows the debug messages of that upload, and clearing it hides them again

The test in the main decision still checks that `Sent ... bytes` is not shown by default.

### Changes to grounding documents

Two additions to section 9.2 of the UI specification. Applied after approval.

````diff
--- a/docs/UI_SPECIFICATION.md
+++ b/docs/UI_SPECIFICATION.md
@@ 9.2 Web page @@
 | **Disconnect** | Closes the connection. Available only while connected. |
+| **Show debug messages** | Shows or hides debug messages in the log, including earlier ones. Off when the page opens. |
@@ 9.2 Web page @@
 error to the log. An upload stops with an error after 120 s.
+
+Debug messages are grey, and hidden unless **Show debug messages** is ticked. There are several for each chunk.
````
