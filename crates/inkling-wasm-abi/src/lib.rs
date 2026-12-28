//! Shared WebAssembly linear-memory allocator and FFI helpers used by all
//! `inkling-*-wasm` crates so allocator boilerplate is never duplicated.

#![allow(unsafe_code)]

use std::alloc::{Layout, alloc, dealloc};
use std::slice;

/// Allocates `bytes` aligned to 8 bytes in linear memory, returning null on zero or invalid layout.
#[must_use]
pub fn alloc_bytes(bytes: usize) -> *mut u8 {
    if bytes == 0 {
        return std::ptr::null_mut();
    }
    let Ok(layout) = Layout::from_size_align(bytes, 8) else {
        return std::ptr::null_mut();
    };
    unsafe { alloc(layout) }
}

/// Frees a buffer previously allocated by [`alloc_bytes`].
///
/// # Safety
/// `ptr` must have been allocated by [`alloc_bytes`] with the same `bytes` size.
pub unsafe fn dealloc_bytes(ptr: *mut u8, bytes: usize) {
    if ptr.is_null() || bytes == 0 {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(bytes, 8) {
        unsafe { dealloc(ptr, layout) };
    }
}

/// Reads a UTF-8 string slice passed across the WASM ABI, returning `""` on null/empty/invalid UTF-8.
///
/// # Safety
/// If `ptr` is non-null and `len > 0`, it must point to `len` valid readable bytes for lifetime `'a`.
#[must_use]
pub unsafe fn read_utf8_arg<'a>(ptr: *const u8, len: usize) -> &'a str {
    if ptr.is_null() || len == 0 {
        return "";
    }
    let bytes = unsafe { slice::from_raw_parts(ptr, len) };
    std::str::from_utf8(bytes).unwrap_or("")
}

/// Exports the standard `wasm_alloc` / `wasm_dealloc` C ABI symbols from a `cdylib` WASM crate.
/// Unmangled only on `wasm32` targets so native binaries can safely link multiple `inkling-*-wasm` crates.
#[macro_export]
macro_rules! export_wasm_allocator {
    () => {
        #[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
        pub extern "C" fn wasm_alloc(bytes: usize) -> *mut u8 {
            $crate::alloc_bytes(bytes)
        }

        #[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
        pub extern "C" fn wasm_dealloc(ptr: *mut u8, bytes: usize) {
            unsafe { $crate::dealloc_bytes(ptr, bytes) };
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alloc_and_dealloc_roundtrip() {
        assert!(alloc_bytes(0).is_null());
        let ptr = alloc_bytes(64);
        assert!(!ptr.is_null());
        unsafe {
            ptr.write_bytes(0xAB, 64);
            assert_eq!(*ptr.add(63), 0xAB);
            dealloc_bytes(ptr, 64);
        }
    }
}
