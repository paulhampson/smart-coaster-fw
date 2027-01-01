# DR-0063: Start update mode from the settings menu

| | |
|---|---|
| **Status** | Approved |
| **Date proposed** | 2027-01-01 |
| **Approved by** | Paul Hampson, 2027-01-01, with one change: the option is hidden on coasters with an old bootloader. The text below includes it |
| **Requirements** | BOOT-09. Also touches SET-03 |
| **Related** | Issue [#122](https://github.com/paulhampson/smart-coaster-fw/issues/122). [OI-0017](../OPEN_ITEMS.md). Builds on [DR-0025](DR-0025-usb-test-image.md) and [DR-0030](DR-0030-start-without-the-display.md) |

## Context

Today, update mode starts only if the button is held while the power is turned on. That is awkward, and easy to get
wrong. BOOT-09 asks for a way to start it from the menu.

Issue #122 lists three points to check first.

### 1. The rule on planned resets

Bootloaders up to release v2026.1.0 stop if a reset leaves the display holding its data line low. Section 10 of the
architecture therefore says to reset from a task at the same priority as the display task. A picture is sent without a
pause at that level, so such a reset never comes in the middle of one.

**The storage task is at that level,** and it is also the task that must write to flash. If it does both, the rule is
followed. It also protects two other things:

- **The clock chip** has the same kind of data line. Its transfers block a higher level, so they too are complete.
- **The flash:** only the storage task writes to it, so no write is cut short.

### 2. Do released bootloaders start update mode when the application asks?

**Yes, v2026.1.0 does.** `embassy-boot` has a state for this, `DfuDetach`. The application can store it with the library's
`mark_dfu()`. The bootloader reads the stored state at power-on, and starts update mode if it is `DfuDetach`.

This was checked on the test coaster on 2027-01-01, with the released file of the bootloader and the state written by the debug
probe:

| Bootloader | After a reset with `DfuDetach` stored | After a second reset | With `Boot` stored |
|---|---|---|---|
| v2026.1.0 | On USB as `SmartCoaster Bootloader` | The same again. The state is still `DfuDetach` | The application |
| v0.3.0 | Update mode, with the state at its own address, `0x1000C000` | The same again | Not checked with its own application |

**v0.3.0 does not matter here.** It expects the state and the application at other addresses, so this application does not run
under it. Older bootloaders have no update mode.

**The screen stays dark.** With v2026.1.0, the screen and LEDs were off in this kind of update mode. The code on `main` has the
same fault. The bootloader sends `Waiting for new firmware transfer` before its display task has started to listen, and a message with
no listener is dropped. With the button it is shown, because the wait for the button gives the display task time to start. The
progress of a transfer should be shown in both cases.

### 3. How does the user leave update mode without installing anything?

**With the button, by turning the power off and on. With the stored state, that does not work today.** Nothing clears
`DfuDetach` when update mode starts, so the coaster returns to update mode every time. The same is true of the bootloader
on `main`. The check above showed this for two resets with v2026.1.0.

| Event | Stored state afterwards | Next start |
|---|---|---|
| Firmware is installed | Changed by the install | New firmware |
| An image fails its check | `Boot` | Existing firmware |
| The power is turned off, or the transfer stops part-way | Still `DfuDetach` | **Update mode again** |

The bootloader can be changed for new coasters. **Coasters in use keep their old one,** so for them the only way out is to
install firmware. The firmware that they already have will do. Nothing is lost, but without a computer the coaster cannot
be used until then.

## Decision

**Add `Update Mode` to the `Device & System` menu. It asks first. On "Yes", the storage task stores `DfuDetach` and resets
the coaster.** In addition:

- **New bootloaders clear the request as soon as they have read it.** Turning the power off and on then leaves update
  mode, as it does after holding the button.
- **New bootloaders show `Waiting for new firmware transfer`.** The display task's subscription is made before the first message
  is sent, so none is dropped.
- **With an old bootloader, the option is not in the menu.** Old means release v2026.1.0 or earlier.

```mermaid
sequenceDiagram
    actor U as User
    participant AM as application_task
    participant ST as storage_task
    participant B as Bootloader

    U->>AM: Update Mode, then Yes
    AM->>ST: Update mode asked for
    ST->>ST: Write settings, drinks and errors that are waiting
    ST->>ST: mark_dfu() stores DfuDetach
    ST->>B: Reset
    B->>B: Read DfuDetach
    B->>B: New bootloaders only: store Boot
    B->>U: Waiting for new firmware transfer
```

- **Nothing is lost.** The storage task first writes what is waiting, so a setting changed just before is kept. The
  reset comes up to about 0.3 s after "Yes", and the menu can be seen for that moment. If the coaster is reading its history,
  as it does just after a start, the reset waits for that.
- **Cancelling:** nothing is stored or reset until the user confirms. `[No]` is highlighted first.
- **If the request cannot be stored,** the coaster does not reset. It stays in the menu, and `Setting not saved` is added
  to the error log.
- **How the application knows the bootloader:** it reads the bootloader's version for the About screen. Bootloaders
  up to v2026.1.0 do not give one. Every later release will clear the request, as this change is released with the first
  of them.
- **An interrupted update,** with a new bootloader: the next start runs the existing firmware. That is the same as after
  holding the button. Power lost while the request is being cleared has the same result.
- **The test image** also takes itself off the USB bus before the reset, as its `reset` command does.

## User interface

The pictures come from the real screen code, at three times their size. The texts and the new item were put in for the
pictures only.

**Menu.** `Device & System` gets one item, before `Back`:

| Now, scrolled to the end | After, on `Update Mode` |
|---|---|
| ![Menu now](../images/decisions/DR-0063-menu-now.png) | ![Menu after](../images/decisions/DR-0063-menu-after.png) |

With an old bootloader, the menu stays as it is now.

**Confirmation.** A new text on the existing screen:

![Confirmation](../images/decisions/DR-0063-confirm.png)

- `[No]` goes back to the menu, with `Update Mode` highlighted.
- `[Yes]` restarts the coaster. The next screen that stays is the bootloader's existing one:

  ![Waiting for new firmware transfer](../images/ui/boot-3.png)

- **LEDs:** purple in the menu and on the confirmation, as now. In update mode they are off, as after holding the button.
- The web page and the command-line tool do not change.

## Why this option

- It uses a state that `embassy-boot` already has, so nothing new is stored and the partitions stay as they are.
- The option is there only where it works well: the screen shows what is going on, and turning the power off and on always
  leaves. Nobody is left with a dark coaster that needs a computer.
- The user is told how to leave before choosing.
- Clearing the request at the start, not at the end, needs no extra button or screen in the bootloader. It covers every way
  in which an update can be given up.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No risk | BOOT-09 stays open |
| Offer the option with an old bootloader too, and warn in the question | Coasters in use would get it with an ordinary update | The screen would stay dark, and only installing firmware would end it. This was proposed first, and the developer chose to hide the option |
| Leave the bootloader as it is | One part less to change | New coasters would also stay in update mode until something is installed |
| A way to leave by button in update mode | No need to remove power | More screens and code in the bootloader. It can be added later |
| Keep the request until an update is complete | After a power cut, an interrupted update could be started again at once | The user could not leave without a computer |
| Ask through RAM or a watchdog register, which a power cut clears | Turning the power off would always leave | Released bootloaders do not look there |
| Receive the firmware in the application | No restart | The application has no USB, and the code would be there twice |

## Consequences

- `smartcoaster-core`: a menu item, a confirmation and a request to the storage task. `smartcoaster-application`: the
  storage task stores the request and resets. `smartcoaster-bootloader-core`: the choice between update mode and
  the application moves here from the bootloader's `main.rs`, where it could not be tested.
- **Coasters in use do not get the option** unless their bootloader is replaced, which needs a debug probe. They start update
  mode with the button, as now.
- A start takes about 0.1 s longer, because the bootloader now really draws `Starting up...`. That message was dropped too.
- The stored format does not change. Settings and history are not touched.
- The update protocol and host tools do not change, and there are no new dependencies.
- OI-0017 stays open for the factory reset (SET-14). It gets a note that this reset follows the rule.

## Benefits

- Updating no longer needs the button to be held at the right moment.
- The choice at power-on gets tests.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A development bootloader from before this change gives a version but does not clear the request. Its screen stays dark | Developers only | Install firmware, or flash the bootloader |
| The display holds its data line in spite of the rule | Very unlikely | Bootloaders that get the option free the line (BOOT-11) |
| Flash wear | None that matters | One or two erases of one sector for each use |

## Verification

Written first, and seen to fail:

| Test | Requirement |
|---|---|
| UI-MENU, UI-SET: reference images of the menu item and of the confirmation. With an old bootloader, the item is not there | BOOT-09, SET-03 |
| CT-APP: "Yes" asks for update mode. "No" does not, and returns to the menu. The same message in any other state does nothing | BOOT-09 |
| CT-STO: what is waiting is written before the request is stored. Without a request, nothing is stored or reset. If storing fails, there is no reset, and the error is logged | BOOT-09 |
| XFR: with `DfuDetach` stored, update mode starts without the button, the state is `Boot` afterwards, and an update then works. After a restart with nothing installed, the application starts. With `Boot`, the button decides, as now | BOOT-09, BOOT-01 |
| SIM-SET: in the simulated coaster, a setting is changed, then `Update Mode` and "No": nothing changes. Then "Yes": the coaster restarts with the request and the setting stored | BOOT-09 |

**On the test coaster,** with the new bootloader: choose the option through the menu, and see the bootloader on USB and its message
on the screen. Reset, and see the application start. Then install firmware from this update mode. With the bootloader of
v2026.1.0: the option is not in the menu.

**No automatic test** for the message that was dropped, because the start of the bootloader runs only on the RP2040. It is
checked on the test coaster, with a picture of the screen.

**Not tested on a coaster:** turning the power off and on, because it cannot be switched yet. A reset stands in for it.

## Changes to grounding documents

They are applied after approval.

**Requirements**, section 9:

```diff
-| BOOT-09 | The user shall be able to start update mode from the settings menu. | Proposed | TN: Feature list |
+| BOOT-09 | The user shall be able to start update mode from the settings menu, after confirming; the default choice shall be "No". If nothing is installed, turning the power off and on shall start the application. | Implemented | `settings_menu/mod.rs`, `start_mode.rs` in `smartcoaster-bootloader-core`. Not offered on coasters with a bootloader from release v2026.1.0 or earlier. |
```

**Architecture**, section 7.2:

```diff
-    Settings --> ConfirmationScreen: Clear logged data<br/>or Clear Error Log
+    Settings --> ConfirmationScreen: Clear logged data,<br/>Clear Error Log or Update Mode
```

Section 8.1, the first choice in the picture, and the text below it:

```diff
-    state -- "No" --> prep
+    state -- "DfuDetach" --> forget["Store Boot"] --> dfu
+    state -- "Swap or Revert" --> prep
```

```diff
+The menu option `Update Mode` stores `DfuDetach` and resets the coaster (section 8.2). The bootloader clears it before it
+starts update mode, so the next start is a normal one. Bootloaders up to release v2026.1.0 do not clear it, and show nothing on
+the screen in this case, so the application hides the option if the bootloader does not give its version.
```

Section 8.2:

```diff
+    Boot --> DfuDetach: mark_dfu() by the application,<br/>for Update Mode in the menu
+    DfuDetach --> Boot: mark_booted() by the bootloader<br/>as update mode starts
```

```diff
-`DfuDetach` is also an `embassy-boot` state. Here it is only held in a local variable to mean "enter update mode".
+The storage task stores `DfuDetach`, after it has written everything that was waiting, and then resets the coaster. If it
+cannot be stored, there is no reset.
```

Section 10:

```diff
 - **Finish the display transfer before a planned reset.** Reset from a task at the same priority as the display task,
   because its writes block that level. A reset in the middle of a transfer can leave the display holding its data line
   low, and older bootloaders then do not start the application.
+  The storage task is such a task. It makes the reset for update mode.
```

**UI specification**, section 6.1:

```diff
 | | Clear Error Log | Action | Confirmation screen (7.3) | |
+| | Update Mode | Action | Confirmation screen (7.3). Not shown with a bootloader from release v2026.1.0 or earlier | |
```

Section 7.3 gets the new confirmation, with the picture and rules from "User interface" above. Section 9.1:

```diff
-Hold the button while powering on, and keep holding it until `Waiting for new firmware transfer` is shown. That takes 2 s
-(BOOT-01). Coasters with the bootloader of release v2026.1.0 need about 4.6 s.
+There are two ways to start update mode:
+
+- **From the menu:** choose `Device & System` > `Update Mode`, then `[Yes]` (BOOT-09). Coasters with a bootloader from release
+  v2026.1.0 or earlier do not have this option.
+- **With the button:** hold it while powering on, and keep holding it until `Waiting for new firmware transfer` is shown.
+  That takes 2 s (BOOT-01). Coasters with the bootloader of release v2026.1.0 need about 4.6 s.
```

Section 10 loses its row for BOOT-09.

**Verification plan**, section 3: the new cases above in CT-APP, CT-STO, XFR and SIM-SET. Section 7.2:

```diff
-| RT-03 | Enter update mode | Holding the button for 2 s enters it; releasing after 1 s starts the application; screens match their references |
+| RT-03 | Enter update mode | Holding the button for 2 s enters it; releasing after 1 s starts the application; choosing it in the menu enters it, and a reset then starts the application; the menu does not offer it with the bootloader of v2026.1.0; screens match their references |
```

Section 9:

```diff
+| BOOT-09 | UI-MENU, UI-SET, CT-APP, CT-STO, XFR, SIM-SET | RT-03 |
```
