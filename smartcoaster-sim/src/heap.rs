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

//! Gives the coaster's tasks a heap of the coaster's size, so that its use can be measured and it can run out.

use core::alloc::{GlobalAlloc, Layout};
use embedded_alloc::LlffHeap;
use std::alloc::System;
use std::cell::Cell;
use std::ptr::addr_of_mut;
use std::sync::atomic::{AtomicUsize, Ordering};

const SIZE: usize = 16 * 1024;

/// Made of larger numbers than bytes, so that it is aligned for anything
static mut MEMORY: [u128; SIZE / 16] = [0; SIZE / 16];
pub static HEAP: LlffHeap = LlffHeap::empty();
static PEAK: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static IN_TASK: Cell<bool> = const { Cell::new(false) };
}

struct CoasterHeap;

#[global_allocator]
static ALLOCATOR: CoasterHeap = CoasterHeap;

fn is_coasters(address: *mut u8) -> bool {
    let start = addr_of_mut!(MEMORY) as usize;
    (start..start + SIZE).contains(&(address as usize))
}

unsafe impl GlobalAlloc for CoasterHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !IN_TASK.get() {
            return unsafe { System.alloc(layout) };
        }
        let address = unsafe { HEAP.alloc(layout) };
        PEAK.fetch_max(HEAP.used(), Ordering::Relaxed);
        address
    }

    unsafe fn dealloc(&self, address: *mut u8, layout: Layout) {
        if is_coasters(address) {
            unsafe { HEAP.dealloc(address, layout) }
        } else {
            unsafe { System.dealloc(address, layout) }
        }
    }
}

pub fn init() {
    unsafe { HEAP.init(addr_of_mut!(MEMORY) as usize, SIZE) }
}

/// Whether memory comes from the coaster's heap from now on.
pub fn use_coasters(in_task: bool) {
    IN_TASK.set(in_task);
}

pub fn size() -> usize {
    SIZE
}

pub fn peak() -> usize {
    PEAK.load(Ordering::Relaxed)
}
