//! Deterministic pixel-dissolve and page-transition wave compute kernel for the
//! Inkling marketing site, compiled to WebAssembly (`wasm32-unknown-unknown`).

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
mod ffi;

const LCG_MULT: u64 = 16_807;
const LCG_MOD: u64 = 2_147_483_647;
const KNUTH_PRIME: u32 = 0x9e37_79b1;
const INV_U32_RANGE: f64 = 1.0 / 4_294_967_296.0;

/// Populates `out` with `width * height` deterministic dissolve thresholds in `[0, 1]`.
///
/// Uses the Park-Miller LCG (`seed = (seed * 16807) % 2147483647`) and returns the number
/// of thresholds written.
#[must_use]
pub fn fill_thresholds(
    width: u32,
    height: u32,
    noise: f32,
    initial_seed: u32,
    out: &mut [f32],
) -> usize {
    if width == 0 || height == 0 {
        return 0;
    }
    let total = (width as usize).saturating_mul(height as usize);
    let count = total.min(out.len());
    let safe_noise = if noise.is_finite() && noise > 0.0 {
        f64::from(noise)
    } else {
        5.0
    };
    let h_minus_1 = f64::from(height - 1);
    let inv_denom = 1.0 / (h_minus_1 + safe_noise);
    let noise_scale = safe_noise * (1.0 / (LCG_MOD as f64)) * inv_denom;
    let w = width as usize;

    let mut seed = u64::from(if initial_seed == 0 { 89 } else { initial_seed }) % LCG_MOD;
    if seed == 0 {
        seed = 89;
    }

    let mut written = 0_usize;
    for y in 0..height {
        let row_base = (h_minus_1 - f64::from(y)) * inv_denom;
        let end = (written + w).min(count);
        for slot in &mut out[written..end] {
            // Mersenne-prime bit-shift reduction for `(seed * 16807) % (2^31 - 1)`.
            let prod = seed * LCG_MULT;
            let folded = (prod & LCG_MOD) + (prod >> 31);
            seed = if folded >= LCG_MOD {
                folded - LCG_MOD
            } else {
                folded
            };
            *slot = ((seed as f64) * noise_scale + row_base) as f32;
        }
        written = end;
        if written >= count {
            break;
        }
    }
    count
}

/// Rasterizes a pixel-dissolve frame into an RGBA buffer (`4` bytes per pixel).
///
/// Runs in a single tight linear-memory pass and returns the number of RGBA bytes written.
#[must_use]
pub fn rasterize_dissolve_rgba(
    thresholds: &[f32],
    amount: f32,
    rgba_fill: [u8; 4],
    out_rgba: &mut [u8],
) -> usize {
    let pixel_count = thresholds.len().min(out_rgba.len() / 4);
    let safe_amount = if amount.is_finite() { amount } else { 0.0 };
    let (pixels, _) = out_rgba[..pixel_count * 4].as_chunks_mut::<4>();
    let (t_quads, t_rem) = thresholds[..pixel_count].as_chunks::<4>();
    let (p_quads, p_rem) = pixels.as_chunks_mut::<4>();
    for (tq, pq) in t_quads.iter().zip(p_quads.iter_mut()) {
        for lane in 0..4 {
            pq[lane] = if tq[lane] < safe_amount {
                rgba_fill
            } else {
                [0; 4]
            };
        }
    }
    for (&threshold, px) in t_rem.iter().zip(p_rem.iter_mut()) {
        *px = if threshold < safe_amount {
            rgba_fill
        } else {
            [0; 4]
        };
    }
    pixel_count * 4
}

/// Computes deterministic per-tile wave stagger timings in `[0, 1]` for `columns * rows` tiles.
///
/// Uses a Knuth multiplicative hash and returns the number of timings written.
#[must_use]
pub fn fill_page_wave(columns: u32, rows: u32, out: &mut [f32]) -> usize {
    if columns == 0 || rows == 0 {
        return 0;
    }
    let total = (columns as usize).saturating_mul(rows as usize);
    let count = total.min(out.len());
    let cols = columns as usize;
    let r_minus_1 = f64::from(rows - 1);
    let inv_denom = 1.0 / (f64::from(rows) + 3.0);
    let jitter_scale = 4.0 * INV_U32_RANGE * inv_denom;

    let mut written = 0_usize;
    let mut seq = 1_u32;
    for r in 0..rows {
        let row_base = (r_minus_1 - f64::from(r)) * inv_denom;
        let end = (written + cols).min(count);
        for slot in &mut out[written..end] {
            let mixed = seq.wrapping_mul(KNUTH_PRIME);
            seq = seq.wrapping_add(1);
            let jitter_u32 = f64::from(mixed ^ (mixed >> 16));
            *slot = (jitter_u32 * jitter_scale + row_base) as f32;
        }
        written = end;
        if written >= count {
            break;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thresholds_match_js_park_miller_sequence() {
        let mut out = vec![0.0_f32; 20 * 10];
        let written = fill_thresholds(20, 10, 5.0, 89, &mut out);
        assert_eq!(written, 200);
        // Verify first element matches (10 - 1 - 0 + 5 * ((89 * 16807) % 2147483647) / 2147483647) / 14
        let seed1 = 89_u64 * 16_807;
        let expected0 = (9.0 + 5.0 * (seed1 as f64) / 2_147_483_647.0) / 14.0;
        assert!((f64::from(out[0]) - expected0).abs() < 1e-6);
        assert!(out.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0));
    }

    #[test]
    fn rasterize_dissolve_writes_fill_and_clears_others() {
        let thresholds = [0.1_f32, 0.5, 0.9, 0.25];
        let mut rgba = vec![99_u8; 16];
        let written = rasterize_dissolve_rgba(&thresholds, 0.3, [12, 34, 56, 255], &mut rgba);
        assert_eq!(written, 16);
        assert_eq!(&rgba[0..4], &[12, 34, 56, 255]);
        assert_eq!(&rgba[4..8], &[0, 0, 0, 0]);
        assert_eq!(&rgba[8..12], &[0, 0, 0, 0]);
        assert_eq!(&rgba[12..16], &[12, 34, 56, 255]);
    }

    #[test]
    fn page_wave_matches_knuth_hash_formula() {
        let mut out = vec![0.0_f32; 18 * 10];
        let written = fill_page_wave(18, 10, &mut out);
        assert_eq!(written, 180);
        let mixed0 = 1_u32.wrapping_mul(0x9e37_79b1);
        let jitter0 = f64::from(mixed0 ^ (mixed0 >> 16)) / 4_294_967_296.0;
        let expected0 = (9.0 + jitter0 * 4.0) / 13.0;
        assert!((f64::from(out[0]) - expected0).abs() < 1e-6);
    }
}
