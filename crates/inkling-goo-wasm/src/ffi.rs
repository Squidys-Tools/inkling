#![allow(
    unsafe_code,
    unreachable_pub,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use std::alloc::{Layout, alloc, dealloc};
use std::slice;

const GOO_HEIGHT: u32 = 44;
const SPACING: f32 = 12.0;
const BODY_RADIUS: f32 = 11.5;
const BACK_BAND: f32 = 48.0;
const AHEAD_BAND: f32 = 32.0;
const FIELD_EPS: f32 = 1e-4;

#[inline]
fn smooth(edge0: f32, edge1: f32, value: f32) -> f32 {
    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Clone, Copy)]
struct RowBlob {
    x: f32,
    y: f32,
    r2: f32,
    dy2: f32,
}

/// Computes the exact liquid-progress goo alpha channel (`stride 4, offset 3`) for a
/// `width x gooHeight` RGBA buffer, matching `apps/renderer/src/shell/gooCpu.ts`.
pub fn paint_goo_alpha_into(width: u32, seconds: f32, front: f32, rgba: &mut [u8]) -> usize {
    let w = width as usize;
    let h = GOO_HEIGHT as usize;
    let needed = w.saturating_mul(h).saturating_mul(4);
    if w == 0 || rgba.len() < needed || !seconds.is_finite() || !front.is_finite() {
        return 0;
    }

    let mut blobs: Vec<RowBlob> = Vec::with_capacity(w / 12 + 8);
    let body_end = (width as f32).min(front - 10.0);
    let mut bx = SPACING * 0.5;
    while bx < body_end {
        blobs.push(RowBlob {
            x: bx,
            y: (GOO_HEIGHT as f32) * 0.5 + 2.5 * (seconds * 1.4 + bx * 0.3).sin(),
            r2: BODY_RADIUS * BODY_RADIUS,
            dy2: 0.0,
        });
        bx += SPACING;
    }

    let grow = smooth(0.0, 6.0, front);
    if grow > 0.0 {
        let half_h = (GOO_HEIGHT as f32) * 0.5;
        let lobes = [
            (
                front - 4.0 + 3.0 * (seconds * 1.9 + 0.5).sin(),
                half_h - 7.0 + 2.0 * (seconds * 1.3).sin(),
                6.0 * grow,
            ),
            (
                front - 3.0 + 3.0 * (seconds * 2.3 + 2.1).sin(),
                half_h + 7.0 + 2.0 * (seconds * 1.7 + 1.0).sin(),
                6.0 * grow,
            ),
            (
                front + 1.0 + 4.0 * (seconds * 2.6).sin(),
                half_h + 2.0 * (seconds * 3.1).sin(),
                5.0 * grow,
            ),
            (
                front + 8.0 + 3.0 * (seconds * 3.4).sin(),
                half_h - 3.0 + 2.0 * (seconds * 2.2).sin(),
                3.2 * smooth(4.0, 14.0, front),
            ),
        ];
        for (x, y, r) in lobes {
            blobs.push(RowBlob {
                x,
                y,
                r2: r * r,
                dy2: 0.0,
            });
        }
    }

    let low = (front - BACK_BAND).floor().max(0.0).min(width as f32) as usize;
    let high = (front + AHEAD_BAND)
        .ceil()
        .max(low as f32)
        .min(width as f32) as usize;

    for row in 0..h {
        let y = row as f32 + 0.5;
        for blob in &mut blobs {
            let dy = y - blob.y;
            blob.dy2 = dy * dy + FIELD_EPS;
        }
        let offset = row * w * 4 + 3;
        for col in 0..low {
            rgba[offset + col * 4] = 255;
        }
        for col in low..high {
            let x = col as f32 + 0.5;
            let mut field = 0.0_f32;
            for blob in &blobs {
                let dx = x - blob.x;
                field += blob.r2 / (dx * dx + blob.dy2);
            }
            rgba[offset + col * 4] = (smooth(0.9, 1.3, field) * 255.0).round() as u8;
        }
        for col in high..w {
            rgba[offset + col * 4] = 0;
        }
    }
    needed
}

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
pub extern "C" fn goo_paint_alpha(
    width: u32,
    seconds: f32,
    front: f32,
    rgba_ptr: *mut u8,
    rgba_len: usize,
) -> usize {
    if rgba_ptr.is_null() || rgba_len == 0 {
        return 0;
    }
    let rgba = unsafe { slice::from_raw_parts_mut(rgba_ptr, rgba_len) };
    paint_goo_alpha_into(width, seconds, front, rgba)
}
