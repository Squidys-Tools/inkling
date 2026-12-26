//! The most memory a reader may take. A PDF of two kilobytes can unpack to as much as there is.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};

struct Limited;

#[global_allocator]
static MEMORY: Limited = Limited;

/// No limit while it is zero, as in the service itself.
static MOST: AtomicIsize = AtomicIsize::new(0);
static TAKEN: AtomicIsize = AtomicIsize::new(0);

/// Ends this process when it comes to hold more than `bytes`, from here on.
pub fn limit(bytes: isize) {
    MOST.store(bytes, Relaxed);
}

/// Whether this process reads for the service, and may take what the service itself should not.
pub fn is_limited() -> bool {
    MOST.load(Relaxed) != 0
}

/// Counts what is taken, and says whether it may be.
fn take(bytes: usize) -> bool {
    let most = MOST.load(Relaxed);
    if most == 0 {
        return true;
    }
    let bytes = bytes as isize;
    let is_room = TAKEN.fetch_add(bytes, Relaxed).saturating_add(bytes) <= most;
    if !is_room {
        TAKEN.fetch_sub(bytes, Relaxed);
    }
    is_room
}

fn give_back(bytes: usize) {
    if MOST.load(Relaxed) != 0 {
        TAKEN.fetch_sub(bytes as isize, Relaxed);
    }
}

// SAFETY: every call goes to the system's allocator as it came, or answers null, as one may when
// there is no memory left.
unsafe impl GlobalAlloc for Limited {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !take(layout.size()) {
            return std::ptr::null_mut();
        }
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if !take(layout.size()) {
            return std::ptr::null_mut();
        }
        System.alloc_zeroed(layout)
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        give_back(layout.size());
        System.dealloc(block, layout);
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if !take(size) {
            return std::ptr::null_mut();
        }
        give_back(layout.size());
        System.realloc(block, layout, size)
    }
}
