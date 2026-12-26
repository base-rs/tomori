// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The system's allocator, counting what a thread allocates and frees while it says it is counting.
use std::alloc::{GlobalAlloc, Layout as Memory, System};
use std::cell::Cell;

/// The system's allocator, counting each allocation and free on a thread that is counting.
pub struct Counting;

thread_local! {
    /// Whether this thread counts its allocations and frees.
    pub static COUNTING: Cell<bool> = const { Cell::new(false) };
    /// How many allocations and frees this thread has counted.
    pub static COUNTED: Cell<usize> = const { Cell::new(0) };
}

fn count() {
    // Without a thread's locals, as as it ends, nothing is counted.
    let _ = COUNTING.try_with(|counting| {
        if counting.get() {
            COUNTED.with(|counted| counted.set(counted.get() + 1));
        }
    });
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Memory) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Memory) {
        count();
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Memory, size: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(pointer, layout, size) }
    }
}
