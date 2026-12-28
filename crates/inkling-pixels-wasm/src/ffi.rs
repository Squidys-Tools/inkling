#![allow(
    unsafe_code,
    unreachable_pub,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use std::alloc::{Layout, alloc, dealloc};
use std::slice;

use crate::{fill_page_wave, fill_thresholds, rasterize_dissolve_rgba};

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
pub extern "C" fn pixels_fill_thresholds(
    width: u32,
    height: u32,
    noise: f32,
    seed: u32,
    out_ptr: *mut f32,
    out_len: usize,
) -> usize {
    if out_ptr.is_null() || out_len == 0 {
        return 0;
    }
    let out = unsafe { slice::from_raw_parts_mut(out_ptr, out_len) };
    fill_thresholds(width, height, noise, seed, out)
}

#[unsafe(no_mangle)]
pub extern "C" fn pixels_rasterize_rgba(
    thresh_ptr: *const f32,
    thresh_len: usize,
    amount: f32,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
    out_ptr: *mut u8,
    out_len: usize,
) -> usize {
    if thresh_ptr.is_null() || out_ptr.is_null() || thresh_len == 0 || out_len < 4 {
        return 0;
    }
    let thresholds = unsafe { slice::from_raw_parts(thresh_ptr, thresh_len) };
    let out = unsafe { slice::from_raw_parts_mut(out_ptr, out_len) };
    rasterize_dissolve_rgba(thresholds, amount, [r, g, b, a], out)
}

#[unsafe(no_mangle)]
pub extern "C" fn pixels_fill_page_wave(
    columns: u32,
    rows: u32,
    out_ptr: *mut f32,
    out_len: usize,
) -> usize {
    if out_ptr.is_null() || out_len == 0 {
        return 0;
    }
    let out = unsafe { slice::from_raw_parts_mut(out_ptr, out_len) };
    fill_page_wave(columns, rows, out)
}
