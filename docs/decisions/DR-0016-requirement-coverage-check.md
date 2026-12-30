# DR-0016: Check in CI that every requirement has a test

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-30 |
| **Approved by** | *Waiting for the developer* |
| **Requirements** | BOOT-01 and BOOT-06 get their first tests off the device. No status changes |
| **Related** | Verification plan, section 9 and check ST-6. New open item OI-0014. OI-0011 also covers the bootloader change |

## Context

The verification plan says that CI fails if a requirement marked Implemented or Partial has no test (ST-6). That check
does not exist yet. Tests already carry requirement IDs, but nothing reads them, so a missing test goes unnoticed.

A trial script compared the IDs in the source with [REQUIREMENTS.md](../REQUIREMENTS.md) and with the tables in section 9
of the plan. Of 70 such requirements, all but six have a test:

| Requirement | Why it has no test | Can CI test it? |
|---|---|---|
| BOOT-01, hold the button for update mode | The check is in the bootloader's `main.rs`, which builds only for the RP2040 | Yes, if the check moves |
| BOOT-06, go back if new firmware does not confirm | The simulated coaster always confirms | Yes |
| SYS-05, CI builds everything | The build jobs are the check (ST-2) | It already does |
| SYS-01, runs on PCB revision 1 | It is about the real board | No |
| SYS-04, task priorities | The simulated coaster never interrupts a task | No |
| SYS-06, release tags | Only a release shows it | No |

The trial also found one wrong entry. The table says that UT-CALC tests TGT-06, but those calculations do not know which
kind of target is set. CT-MON does test it.

What limits the choice:

- The on-target tests do not exist yet, so something must be decided about requirements that only a coaster can show.
- The check must not make the project look better tested than it is.

## Decision

Add `cargo xtask coverage`, run it in the `static` job, and add the tests that can be written without a coaster.
Requirements that only a coaster or a release can show do not fail the check, but every run lists them as not checked.

**1. The check.** It has three inputs: the IDs on the tests, the tables in section 9 of the plan, and REQUIREMENTS.md.

```mermaid
flowchart LR
    tags["IDs on tests<br/>Rust and web page"] --> cov["cargo xtask coverage"]
    plan["Tables in section 9<br/>of the plan"] --> cov
    reqs["REQUIREMENTS.md<br/>status of each"] --> cov
    cov -- "a gap, or a wrong table" --> fail["CI fails,<br/>and names each one"]
    cov -- "only a coaster<br/>can show it" --> list["Listed as<br/>not checked yet"]
```

It fails if:

- an Implemented or Partial requirement has no row in the tables, or another requirement has one
- a row names a test suite, such as CT-MON, in which no test has that ID
- the only tests with that ID are expected failures or are ignored
- a test has an ID that does not exist
- a row says that only a coaster can show it, but a test has its ID
- a row names no test at all, on or off the device

It reads the source as text, so it needs no dependency and no build of the tests.

**2. Requirements that only a coaster can show.** The list is the rows with `-` under "Off device". Today that would be
SYS-01, SYS-04 and SYS-06. To add one, the plan must change, and the developer approves that. Nothing is hidden in the
code of the check. When the on-target tests exist, the check will need them too (OI-0014).

**3. BOOT-06.** The simulated coaster in update mode gets a way to start without confirming. New tests check that the
next start brings the old firmware back, and that confirmed firmware stays. The swap code is the real one.

**4. BOOT-01.** The button check, about 15 lines, moves from `smartcoaster-bootloader` to
`smartcoaster-bootloader-core`. It takes any input pin. Its steps, its timing and what it shows stay the same. Tests with
a virtual clock and a fake pin check a 2 s hold, an early release, and a button that is not pressed.

## Why this option

- The tables already say how each requirement is tested. The check makes sure that they stay true.
- The three that CI cannot show stay visible, and the list can grow only with approval.
- BOOT-01 is how a user updates the coaster. A mistake there would otherwise show only on a coaster.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No work | A requirement can lose its test, or never get one, and nobody notices |
| Leave BOOT-01 to a coaster | The bootloader does not change | Four requirements would wait instead of three. This is the choice to make if the bootloader should not be touched now |
| Fail CI until the on-target tests exist | The strictest | CI would fail for every pull request for a long time, so people would learn to ignore it |
| Give those requirements a status such as "Not verified" | Shows it in REQUIREMENTS.md | The status says what is built, not how it is tested. The plan's tables already say that |
| Keep the list of exceptions in the check's code | Simple to read | It could differ from the plan, and could change without approval of the plan |
| Only check that some test has each ID | Less code | It would not have found the wrong entry for TGT-06 |
| Read the Rust source with a parser crate | Copes with any layout | It adds dependencies for a few lines of text that `rustfmt` already keeps in one form |

## Consequences

- A pull request that builds a requirement must add its row and its tests, or CI fails. The plan already asks for this.
- The first comment of a test file must start with the name of its suite. Files named in the tables already do this.
- The bootloader's code moves, so its binary changes. Coasters in use keep their old bootloader, and nothing changes for
  the host tools, stored data or the application.
- `smartcoaster-bootloader-core` gets two more dependencies, `embassy-time` and `embedded-hal`. Both are already used in
  the workspace, so there is no new dependency to review.

## Benefits

- CI shows at once when a requirement loses its last test.
- The tables in the plan can be trusted.
- Two more requirements, both about recovering or updating a coaster, are tested in every pull request.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| An ID on a test does not prove that the test is a good one | Likely, moderate | The check does not claim it. Review still matters |
| The moved button check behaves differently on a coaster | Unlikely, serious: update mode could not be started | The steps stay the same, and the tests cover them. OI-0011 already asks for RT-03 on a coaster before a bootloader is released |
| BOOT-06 passes in CI, but the application confirms too early or never | Possible, moderate | The test covers the swap, not when `main.rs` confirms. RT-08 stays the on-target test |
| The check misreads an unusual layout and misses a test | Possible, minor | It then fails and names the requirement, so it is noticed |
| A test program has IDs but no CI job runs it | Unlikely, moderate | Every crate with IDs is in a CI job today. Review a new crate for this |

## Verification

Tests are written first and seen to fail.

| Test | Requirements |
|---|---|
| The rules of `cargo xtask coverage`, each with a small made-up plan, requirements file and source | None: it is a check, not a product function |
| Firmware that does not confirm is replaced by the old one; firmware that confirms stays | BOOT-06 |
| Holding for 2 s starts update mode; releasing early, or not pressing, does not | BOOT-01 |

The check is also run on the real files, with a test's ID removed, to see that it fails. All other tests, format, lint,
both firmware builds and the size check are run too.

**Not tested:** nothing is run on a coaster. SYS-01, SYS-04 and SYS-06 stay unchecked, and so does the button check on a
real pin.

## Changes to grounding documents

Applied after approval. REQUIREMENTS.md does not change.

````diff
diff --git a/AGENTS.md b/AGENTS.md
--- a/AGENTS.md
+++ b/AGENTS.md
@@ -136,2 +136,3 @@ Dependencies already in use when this rule was added have not been reviewed.
 | Check firmware size, after building | `cargo xtask size` |
+| Check that every requirement has a test | `cargo xtask coverage` |
 | Check dependencies | `cargo deny check -W unsound -W unmaintained` |
diff --git a/docs/ARCHITECTURE.md b/docs/ARCHITECTURE.md
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ -119,3 +119,3 @@ flowchart TD
         appcore["smartcoaster-core<br/>application logic with no hardware types"]
-        blcore["smartcoaster-bootloader-core<br/>firmware download loop"]
+        blcore["smartcoaster-bootloader-core<br/>button check, firmware download loop"]
         msgs["smartcoaster-messages<br/>update protocol"]
@@ -157,4 +157,5 @@ the pin assignments, the flash layout, and the few lines that connect each RP204
 
-`smartcoaster-bootloader-core` holds the loop that receives new firmware, for the same reason. It works with any byte
-stream and any flash. `smartcoaster-bootloader` gives it the USB connection, the flash partitions and the display.
+`smartcoaster-bootloader-core` holds the button check at power-on and the loop that receives new firmware, for the same
+reason. They work with any input pin, byte stream and flash. `smartcoaster-bootloader` gives them the button, the USB
+connection, the flash partitions and the display.
 `smartcoaster-bootloader-sim` gives it a flash in memory, and a serial port or pipe, so that the host tools can be tested
@@ -1005,3 +1006,4 @@ A hard fault in the bootloader resets the device.
 update tools send. `cargo xtask size` checks the built firmware against its flash limits and static RAM baseline.
-`cargo xtask update-golden` rewrites the reference images of the screens.
+`cargo xtask update-golden` rewrites the reference images of the screens. `cargo xtask coverage` checks that every
+requirement that is built has a test.
 
diff --git a/docs/OPEN_ITEMS.md b/docs/OPEN_ITEMS.md
--- a/docs/OPEN_ITEMS.md
+++ b/docs/OPEN_ITEMS.md
@@ -22 +22,2 @@ IDs always increase and are never reused. Closed items stay in the table.
 | OI-0013 | SIM-SOAK keeps each visit to the menu short, makes at most about two monitoring changes in it, and never calibrates, because of [#7](https://github.com/paulhampson/smart-coaster-fw/issues/7). It also turns the encoder at 10 steps per second, because of [#11](https://github.com/paulhampson/smart-coaster-fw/issues/11). Remove each limit when its bug is fixed. | Open | 2026-12-30 | | |
+| OI-0014 | SYS-01 and SYS-04 can only be shown on a coaster, and SYS-06 only by a release, so no test has checked them yet. `cargo xtask coverage` lists them. When `smartcoaster-on-target` exists, make the check also need a test for each on-target ID in section 9 of the verification plan. | Open | 2026-12-30 | | |
diff --git a/docs/VERIFICATION_PLAN.md b/docs/VERIFICATION_PLAN.md
--- a/docs/VERIFICATION_PLAN.md
+++ b/docs/VERIFICATION_PLAN.md
@@ -68,4 +68,4 @@ Three decisions shape the plan:
 
-- CI builds the bootloader, application, command-line tool and web page, and runs the L0 static checks except ST-4 and
-  ST-6. The `unit and component` job runs all the unit tests (section 3.2) and component tests (section 3.3). It also
+- CI builds the bootloader, application, command-line tool and web page, and runs the L0 static checks except ST-4.
+  The `unit and component` job runs all the unit tests (section 3.2) and component tests (section 3.3). It also
   compares every screen in section 3.4 with its reference image, and runs XFR. The `system` job runs SIM and CLI, and the
@@ -125,3 +125,3 @@ settings can be faked without further change.
 | ST-5 | `cargo deny` | A dependency has a known vulnerability, an incompatible licence, or comes from an unapproved source. Unsound, unmaintained and yanked dependencies are reported but do not fail |
-| ST-6 | Requirement coverage (section 9) | An Implemented or Partial requirement has no test |
+| ST-6 | Requirement coverage: `cargo xtask coverage` | An Implemented or Partial requirement has no test, or the tables in section 9 are wrong |
 
@@ -206,3 +206,3 @@ and start-up swap, with its flash in memory. After each transfer, the tests chec
 |---|---|---|
-| XFR | Real download loop and real host session joined by an in-memory link | Complete transfer; corrupt, lost, repeated and out-of-order chunks; wrong hash; image of exactly one chunk, one byte over, and too large; link lost at each stage |
+| XFR | Real download loop and real host session joined by an in-memory link | Complete transfer; corrupt, lost, repeated and out-of-order chunks; wrong hash; image of exactly one chunk, one byte over, and too large; link lost at each stage; new firmware that does not confirm that it started. Also the button check at power-on, on a fake pin |
 | CLI | `firmware-loader-cli` against a simulated bootloader on a pseudo-terminal | Success; progress; rejection gives an error and non-zero exit code; unplugged part-way; no port found; options |
@@ -547,4 +547,18 @@ Tests carry the IDs of the requirements they check, for example `#[req("MON-05")
 `smartcoaster-test-macros` checks the form of the ID and leaves the test unchanged. The on-target program also lists the
-IDs with `--list`. ST-6 collects them from the source and compares them with REQUIREMENTS.md. A test of a shared helper
-that no requirement describes, such as UT-UTIL, has no ID.
+IDs with `--list`. The web page tests have the IDs at the start of their names. A test of a shared helper that no
+requirement describes, such as UT-UTIL, has no ID.
+
+ST-6 collects the IDs from the source, and compares them with the tables below and with REQUIREMENTS.md. It fails if:
+
+- an Implemented or Partial requirement has no row, or another requirement has one
+- a row names an off-device suite in which no test has that ID. The first comment of a test file starts with the name of
+  its suite. For a static check, such as ST-2, it only checks that section 3.1 lists it
+- every test with that ID is an expected failure (section 8.3) or is ignored
+- a test has an ID that is not in REQUIREMENTS.md
+
+**Requirements that only a coaster can show.** These have `-` under "Off device", and the last column says what will show
+them. ST-6 does not fail for them, but lists them as "not checked yet" on every run. It does fail if a test has the ID of
+such a requirement, because the row is then out of date, or if both columns are `-`. A new `-` is a change to this plan,
+so the developer must approve it. When the on-target tests exist, ST-6 will also need a test for each on-target ID
+(OI-0014).
 
@@ -586,3 +600,3 @@ the pull request that builds it.
 | TGT-05 | CT-MON | HT-05 |
-| TGT-06 | UT-CALC, CT-MON | HT-05 |
+| TGT-06 | CT-MON | HT-05 |
 
@@ -648,3 +662,3 @@ the pull request that builds it.
 |---|---|---|
-| BOOT-01 | - | RT-03 |
+| BOOT-01 | XFR | RT-03 |
 | BOOT-02 | UI-BOOT | RT-03 |
@@ -653,3 +667,3 @@ the pull request that builds it.
 | BOOT-05 | UT-HOST, XFR | RT-05 |
-| BOOT-06 | - | RT-08 |
+| BOOT-06 | XFR | RT-08 |
 | BOOT-07 | UT-MSG, XFR | RT-04 |
````
