# Open items

Unanswered questions, unproven assumptions and work put off for later. [AGENTS.md](../AGENTS.md) has the rules. Bugs are
tracked in [GitHub issues](https://github.com/paulhampson/smart-coaster-fw/issues), not here.

IDs always increase and are never reused. Closed items stay in the table.

| ID | Item | Status | Opened | Closed | Outcome |
|---|---|---|---|---|---|
| OI-0001 | Once the daily target time has passed, all of the remaining target is treated as due now, until midnight. Is that intended? See [#17](https://github.com/paulhampson/smart-coaster-fw/issues/17). | Open | 2026-12-28 | | |
| OI-0002 | Operating the button and encoder through the RP2040 pad registers has not been tried on a coaster. The on-target tests depend on it (verification plan, sections 4.2 and 6.2). | Open | 2026-12-28 | | |
| OI-0003 | Choose a USB hub that can switch off power for the test rig, and check that it really cuts power (verification plan, section 6). | Open | 2026-12-28 | | |
| OI-0004 | The USB command interface has not been tried on a coaster. Check that it answers within 1 second during flash erases and heavy load, and that it reconnects after a reset (verification plan, section 4). | Open | 2026-12-29 | | |
| OI-0005 | The planned USB features NVM-10 and NVM-11 will also need the application's USB connection. Decide how the test image offers both them and the test commands. | Open | 2026-12-29 | | |
| OI-0006 | The kinds of `clippy` finding that existed when the lint check was added are allowed by name in `[lints.clippy]` in each crate's `Cargo.toml`. Fix them and shorten the lists as the code gets tests. | Open | 2026-12-29 | | |
| OI-0007 | `cargo deny` reports unsound, unmaintained and yanked crates without failing. They include `heapless`, `circular-buffer`, `static_cell` and `chrono`. Check whether any affects the coaster or the tools, and update or replace them. | Open | 2026-12-29 | | |
| OI-0008 | `SetNumberScreen` relies on subtraction wrapping round when a digit is turned below zero. The released firmware is built that way and shows 0. A computer test build panics instead, so no test covers it. Use an explicit wrapping or saturating subtraction. | Open | 2026-12-30 | | |
| OI-0009 | Turning the encoder back on the first monitoring layout, or on the first line of the About screen, relies on subtraction wrapping round, as in OI-0008. The released firmware is built that way and works. A computer test build panics instead, so no test covers it. Use an explicit wrapping subtraction. | Open | 2026-12-30 | | |
| OI-0010 | `DISPLAY_MIRROR` has not been read from a coaster. Check that a debug probe finds it by name in the release image and reads complete frames while the firmware runs (verification plan, section 5). | Open | 2026-12-30 | | |
| OI-0011 | The bootloader with the download loop in `smartcoaster-bootloader-core` has not been run on a coaster. Install firmware over USB with it, and try a damaged image, before a bootloader is released (verification plan, RT-03 to RT-06). | Open | 2026-12-30 | | |
| OI-0012 | A flash write or erase turns interrupts off. If that happens while a scale reading is being clocked out, the clock line could stay high for more than 60 µs, which resets the HX711 and gives one wrong reading. Check on a coaster whether this happens, and whether it is ever taken as a vessel being moved. | Open | 2026-12-30 | | |
| OI-0013 | SIM-SOAK keeps each visit to the menu short, makes at most about two monitoring changes in it, and never calibrates, because of [#7](https://github.com/paulhampson/smart-coaster-fw/issues/7). It also turns the encoder at 10 steps per second, because of [#11](https://github.com/paulhampson/smart-coaster-fw/issues/11). Remove each limit when its bug is fixed. | Open | 2026-12-30 | | |
| OI-0014 | SYS-01 and SYS-04 can only be shown on a coaster, and SYS-06 only by a release, so no test has checked them yet. `cargo xtask coverage` lists them. When `smartcoaster-on-target` exists, make the check also need a test for each on-target ID in section 9 of the verification plan. | Open | 2026-12-30 | | |
