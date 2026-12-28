#![allow(
    unsafe_code,
    unreachable_pub,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use std::alloc::{Layout, alloc, dealloc};
use std::slice;

use crate::DemoSearchIndex;

#[unsafe(no_mangle)]
pub extern "C" fn wasm_alloc(bytes: usize) -> *mut u8 {
    if bytes == 0 {
        return std::ptr::null_mut();
    }
    let Ok(layout) = Layout::from_size_align(bytes, 8) else {
        return std::ptr::null_mut();
    };
    unsafe { alloc(layout) }
}

#[unsafe(no_mangle)]
pub extern "C" fn wasm_dealloc(ptr: *mut u8, bytes: usize) {
    if ptr.is_null() || bytes == 0 {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(bytes, 8) {
        unsafe { dealloc(ptr, layout) };
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn search_index_new() -> *mut DemoSearchIndex {
    Box::into_raw(Box::new(DemoSearchIndex::new()))
}

#[unsafe(no_mangle)]
pub extern "C" fn search_index_free(ptr: *mut DemoSearchIndex) {
    if !ptr.is_null() {
        unsafe {
            drop(Box::from_raw(ptr));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn search_index_clear(ptr: *mut DemoSearchIndex) {
    if let Some(index) = unsafe { ptr.as_mut() } {
        index.clear();
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn search_index_remove(ptr: *mut DemoSearchIndex, slot: u32) {
    if let Some(index) = unsafe { ptr.as_mut() } {
        index.remove(slot);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn search_index_upsert(
    ptr: *mut DemoSearchIndex,
    slot: u32,
    recency_rank: u32,
    title_ptr: *const u8,
    title_len: usize,
    text_ptr: *const u8,
    text_len: usize,
) {
    let Some(index) = (unsafe { ptr.as_mut() }) else {
        return;
    };
    let title = if title_ptr.is_null() || title_len == 0 {
        ""
    } else {
        let bytes = unsafe { slice::from_raw_parts(title_ptr, title_len) };
        std::str::from_utf8(bytes).unwrap_or("")
    };
    let text = if text_ptr.is_null() || text_len == 0 {
        ""
    } else {
        let bytes = unsafe { slice::from_raw_parts(text_ptr, text_len) };
        std::str::from_utf8(bytes).unwrap_or("")
    };
    index.upsert(slot, recency_rank, title, text);
}

#[unsafe(no_mangle)]
pub extern "C" fn search_index_query(
    ptr: *const DemoSearchIndex,
    query_ptr: *const u8,
    query_len: usize,
    limit: usize,
    out_slots_ptr: *mut u32,
    out_len: usize,
) -> usize {
    let Some(index) = (unsafe { ptr.as_ref() }) else {
        return 0;
    };
    if out_slots_ptr.is_null() || out_len == 0 {
        return 0;
    }
    let query = if query_ptr.is_null() || query_len == 0 {
        ""
    } else {
        let bytes = unsafe { slice::from_raw_parts(query_ptr, query_len) };
        std::str::from_utf8(bytes).unwrap_or("")
    };
    let hits = index.search(query, limit.min(out_len));
    let out = unsafe { slice::from_raw_parts_mut(out_slots_ptr, out_len) };
    let count = hits.len().min(out_len);
    out[..count].copy_from_slice(&hits[..count]);
    count
}
