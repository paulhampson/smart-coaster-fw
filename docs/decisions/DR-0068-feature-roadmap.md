# DR-0068: Plan features as six themed releases, starting with totals you can trust

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2027-01-01 |
| **Approved by** | Paul Hampson, 2027-01-01 |
| **Requirements** | New: WGH-09 to WGH-11, MON-16, TGT-10, SET-16, LED-13, TIM-08, TIM-09, NVM-12, NVM-13, HOST-09 to HOST-11. Changed: see below |
| **Related** | [Roadmap](../ROADMAP.md). Opens OI-0025 to OI-0028 in [OPEN_ITEMS.md](../OPEN_ITEMS.md). Gives the answer for OI-0020 |

## Context

51 requirements are not finished, 4 of them Deferred, and nothing says in which order to build them. Many come from short task notes, so
they leave out how a feature should behave. Some depend on others, and some change stored data.

Paul Hampson answered questions about the aims and the behaviour of each feature on 2027-01-01. Section 2 of the roadmap
has the answers.

## Decision

Add [docs/ROADMAP.md](../ROADMAP.md), with six releases of one theme each, and change the requirements as below.

Approval covers the order, and the new and changed requirements. **It does not approve the design of any feature.** Each
one still needs its own decision record, with pictures of any UI change. The order can change later with a new record.

## User interface

None. This record changes only documents.

## Why this option

- Every later theme uses the day's total, so correct totals come first. This was also the choice in the interview.
- Time zones come before daily summaries and USB, because they may change how times are stored.
- One theme for each release gives each a clear purpose, and was chosen in the interview.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | The order stays unclear, and the requirements stay vague |
| Nudging first | The change is easy to see | A reminder based on a wrong total is annoying, and the user could not correct it |
| USB first | Makes settings and debugging easier, and could replace some menus | The largest piece of work. Users without a computer nearby gain nothing. Its data format would be fixed before the time zone decision |
| Release the fixes on `main` now, then start features | Users get many fixes at once, and a smaller first release is easier to check | It was offered in the interview. The choice was to wait for the first features and the release gate |
| Fixed dates | Users know when to expect a release | Features would be cut or rushed to fit |

## Consequences

- The requirements get 14 new entries. Two are replaced, and keep their IDs.
- The button on the monitoring screen will work differently in release 1. That needs its own record.
- No code or stored data changes with this record.

## Benefits

- It is clear what comes next, and what depends on what.
- Requirements are precise enough to write tests from.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| The release gate delays release 1 for a long time | Likely. Existing users wait for fixes | Look at it again when the features are finished (roadmap, section 5) |
| The roadmap goes out of date | Likely, not serious | Update it with each release |
| Later releases are planned in too much detail | Possible, not serious | Releases 5 and 6 are looked at again before they start |

## Verification

No tests, because no behaviour changes. `cargo xtask coverage` must still pass after the requirements are changed.

## Changes to grounding documents

### New requirements

All have the source "Interview, 2027-01-01".

| ID | Requirement | Status |
|---|---|---|
| WGH-09 | The device shall offer a scale mode that shows the live weight. Drinks shall not be counted in it, and the next vessel after it shall count as a new one. | Planned |
| WGH-10 | In scale mode, the user shall be able to set the reading to zero, and to choose grams, ounces or millilitres. | Planned |
| WGH-11 | In scale mode, the user shall be able to start, stop and reset a timer that is shown beside the weight. | Planned |
| MON-16 | The device shall be able to learn the large-drink threshold from the user's history. | Proposed |
| TGT-10 | The user shall be able to change the daily target for the current day only. The device shall suggest a target based on the hours left. The usual target shall return the next day. | Planned |
| SET-16 | Holding the button on the monitoring screen shall open the settings menu. The screen shall show progress while the button is held. | Planned |
| LED-13 | When several LED signals are due at once, the device shall show the one that comes first in a fixed order of priority. | Planned |
| TIM-08 | The user shall be able to set a daily quiet time, or none. During it, the progress LEDs, reminders and display shall be off. Input shall turn on the display. | Planned |
| TIM-09 | The device shall accept a full time zone specification string over USB, and use it in place of TIM-03 and TIM-04. | Planned |
| NVM-12 | The device shall store a summary of each day, with the total and the target, for longer than the log in NVM-04. | Planned |
| NVM-13 | The device shall let a computer read and change the settings, and set the clock, over USB. | Planned |
| HOST-09 | The web page shall let the user read and change the settings, and set the clock from the computer. | Planned |
| HOST-10 | The web page shall show live consumption and the stored history as charts, and let the user save the history as a file. | Planned |
| HOST-11 | A program for Linux, Windows and macOS shall publish the live data to an MQTT broker, so that Home Assistant finds the coaster by itself. | Planned |

### Changed requirements

These are not built yet, so they change once this record is approved.

| ID | New text | Status |
|---|---|---|
| MON-10 | The user shall be able to add to or subtract from today's total, starting from the monitoring screen. The total shall not go below 0. | Planned |
| MON-11 | When a drink is larger than the large-drink threshold, the device shall ask whether the vessel was changed before it counts the drink. If the user says yes, it shall not be counted. If the user says no, or does not answer within a time limit, it shall be counted. | Planned |
| MON-12 | The user shall be able to set the large-drink threshold, or turn the question off. | Planned |
| MON-13 | After the vessel has been absent for a set time, the device shall treat the next one as a new vessel, and not count the difference in weight as a drink. | Planned |
| MON-14 | The user shall be able to set the time in MON-13, or turn it off. | Planned, was Proposed |
| MON-15 | Text unchanged. Note: "Replaced by TGT-10." | Deferred, was Proposed |
| TGT-08 | The user shall be able to choose when the day starts: at midnight, at a set time for rates only, or at a set time for rates and the daily reset. | Planned, was Proposed |
| TGT-09 | The device shall show how many days in a row the daily target was met, or hours in a row in hourly mode. | Planned, was Proposed |
| DSP-11 | When the daily target is reached, the device shall celebrate once a day. The user shall be able to choose the screen and LEDs for a short time, the screen only, an LED pattern until midnight, or nothing. | Planned |
| DSP-15 | The device shall show the total of each of the last 7 or 28 days as a bar graph, with the target. | Planned |
| DSP-16 | The user shall be able to build custom screens from standard widgets on the web page, and send them to the device. | Planned, was Proposed |
| LED-04 | The LEDs shall remind the user when a set time has passed since the last drink. The user shall be able to choose: never, always, or only when behind target; whether a drink, a drink or a press, or time ends it; and the snooze and alert times. | Planned |
| LED-05 | When the vessel is missing, the LEDs shall become more vigorous in steps, at times that the user can set. | Planned |
| LED-06 | Text unchanged. Note: "Replaced by TIM-08." | Deferred, was Planned |
| LED-11 | Text unchanged. | Planned, was Proposed |
| TIM-03 | The user shall be able to set the time zone as an offset from UTC. | Planned |
| TIM-04 | The device shall adjust for daylight saving time by a rule that the user chooses: none, EU or US. | Planned |
| TIM-07 | The device shall offer a Pomodoro mode with work and break times that the user can set. The LEDs shall show the time left, and each break shall prompt a drink. Drinks shall still be counted. | Planned, was Proposed |

### Changes that come with a feature

These are implemented today, so the text changes in the same change as the code. Each needs approval in that feature's
record.

| ID | Change | Release |
|---|---|---|
| SET-02 | A short press on the monitoring screen opens the correction screen. SET-16 covers the settings menu | 1 |
| TGT-04 | A target time of 00:00 means the end of the day. This closes OI-0020 | 1 |
| DSP-10 | The input that turns the display on does nothing else | 1 |
| SET-10 | Replaced by SET-11 for the history | 1 or 2 |
| MON-05, MON-06 | Use the start of the day from TGT-08 | 1 or 2 |
| SET-03 | New menu groups | 2 |
| LED-01 | Use the settings of LED-08 to LED-11 | 2 and 3 |

### Other documents

- **UI specification:** section 10 lists the new and changed requirements. The other sections change with each feature.
- **Architecture and verification plan:** none now. Each feature adds its own rows.
- **README:** a link to the roadmap.
