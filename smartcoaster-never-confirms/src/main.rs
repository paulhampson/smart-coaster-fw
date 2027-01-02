// Copyright (C) 2026 Paul Hampson
//
// This program is free software: you can redistribute it and/or modify it under
// the terms of the GNU General Public License version 3 as  published by the
// Free Software Foundation.
//
// This program is distributed in the hope that it will be useful, but WITHOUT
// ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS
// FOR A PARTICULAR PURPOSE.  See the GNU General Public License for more
// details.
//
// You should have received a copy of the GNU General Public License along with
// this program.  If not, see <https://www.gnu.org/licenses/>.

//! An application for the rollback test on a real coaster (RT-08 in the verification plan). It never tells the bootloader
//! that it has started, so the next start must bring back the version before it. It is never released.

#![no_std]
#![no_main]

use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, write_volatile};
use cortex_m_rt::entry;

/// Shows that the count is that of this program, and not what was in memory before. The test program has it too.
const MARK: u32 = 0x4E43_4E46;

/// The mark, and a count that goes up all the time. The debug probe reads them.
#[unsafe(no_mangle)]
static mut NEVER_CONFIRMS: [u32; 2] = [0; 2];

#[entry]
fn main() -> ! {
    let state = addr_of_mut!(NEVER_CONFIRMS).cast::<u32>();
    let mut count = 0u32;
    loop {
        // SAFETY: nothing else in this program uses it, and there are no interrupts
        unsafe {
            write_volatile(state.add(1), count);
            write_volatile(state, MARK);
        }
        count = count.wrapping_add(1);
        cortex_m::asm::delay(10_000);
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {
        cortex_m::asm::nop();
    }
}
