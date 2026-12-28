#![allow(
    unsafe_code,
    unreachable_pub,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use std::alloc::{Layout, alloc, dealloc};
use std::slice;

use crate::masonry::{CardPlacement, compute_lane_count, solve_masonry, visible_indices};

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
pub extern "C" fn layout_compute_lane_count(
    container_width: f32,
    min_lane_width: f32,
    gap: f32,
) -> u32 {
    u32::from(compute_lane_count(container_width, min_lane_width, gap))
}

/// Solves masonry layout for `count` card heights and writes 6 floats per card
/// `[index, lane, x, y, width, height]` into `out_ptr`. Returns `total_height`.
#[unsafe(no_mangle)]
pub extern "C" fn layout_solve_masonry(
    heights_ptr: *const f32,
    count: usize,
    container_width: f32,
    lanes: u32,
    gap: f32,
    out_ptr: *mut f32,
    out_len: usize,
) -> f32 {
    if heights_ptr.is_null() || out_ptr.is_null() || count == 0 || out_len < count * 6 {
        return 0.0;
    }
    let heights = unsafe { slice::from_raw_parts(heights_ptr, count) };
    let out = unsafe { slice::from_raw_parts_mut(out_ptr, out_len) };
    let lane_u16 = u16::try_from(lanes.clamp(1, 16)).unwrap_or(1);
    let layout = solve_masonry(heights, container_width, lane_u16, gap);
    for (i, p) in layout.placements.iter().enumerate() {
        let base = i * 6;
        out[base] = p.index as f32;
        out[base + 1] = f32::from(p.lane);
        out[base + 2] = p.x;
        out[base + 3] = p.y;
        out[base + 4] = p.width;
        out[base + 5] = p.height;
    }
    layout.total_height
}

/// Computes visible card indices from a packed `[index, lane, x, y, width, height]` buffer.
#[unsafe(no_mangle)]
pub extern "C" fn layout_visible_indices(
    placements_ptr: *const f32,
    count: usize,
    scroll_top: f32,
    viewport_height: f32,
    overscan: f32,
    out_ptr: *mut u32,
    out_len: usize,
) -> usize {
    if placements_ptr.is_null() || out_ptr.is_null() || count == 0 || out_len == 0 {
        return 0;
    }
    let raw = unsafe { slice::from_raw_parts(placements_ptr, count * 6) };
    let mut placements = Vec::with_capacity(count);
    for i in 0..count {
        let base = i * 6;
        placements.push(CardPlacement {
            index: raw[base].max(0.0) as u32,
            lane: raw[base + 1].max(0.0) as u16,
            x: raw[base + 2],
            y: raw[base + 3],
            width: raw[base + 4],
            height: raw[base + 5],
        });
    }
    let visible = visible_indices(&placements, scroll_top, viewport_height, overscan);
    let out = unsafe { slice::from_raw_parts_mut(out_ptr, out_len) };
    let n = visible.len().min(out_len);
    out[..n].copy_from_slice(&visible[..n]);
    n
}
