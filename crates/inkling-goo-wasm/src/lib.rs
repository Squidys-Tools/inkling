//! Rust/WASM metaball goo-liquid field and cover-gradient shader evaluator,
//! offloading per-pixel CPU fallback & GPU uniform computation off the UI main thread.

mod ffi;

pub use ffi::{GOO_HEIGHT, paint_goo_alpha_into};

use serde::{Deserialize, Serialize};

const NEUTRAL_FALLBACK_RGB: [f32; 3] = [0.5, 0.5, 0.5];
const FIELD_EPS: f32 = 1e-4;
const SMOOTHSTEP_HALF_BAND: f32 = 0.12;
const INV_SMOOTHSTEP_BAND: f32 = 1.0 / (2.0 * SMOOTHSTEP_HALF_BAND);
const MAX_STACK_BLOBS: usize = 16;

/// One metaball blob in normalized `[0, 1]` surface coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GooBlob {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

#[derive(Debug, Clone, Copy, Default)]
struct PreparedBlob {
    x: f32,
    y: f32,
    r_sq: f32,
}

#[inline]
#[must_use]
fn prepare_blob(blob: GooBlob) -> Option<PreparedBlob> {
    if !blob.radius.is_finite() || blob.radius <= 0.0 || !blob.x.is_finite() || !blob.y.is_finite()
    {
        return None;
    }
    Some(PreparedBlob {
        x: blob.x,
        y: blob.y,
        r_sq: blob.radius * blob.radius,
    })
}

fn fill_prepared_blobs(blobs: &[GooBlob], out: &mut Vec<PreparedBlob>) {
    out.clear();
    out.extend(blobs.iter().copied().filter_map(prepare_blob));
}

#[inline]
fn precompute_row_dy_sq(prepared: &[PreparedBlob], py: f32, row_dy_sq: &mut [f32]) {
    for (blob, dy_slot) in prepared.iter().zip(row_dy_sq.iter_mut()) {
        let dy = py - blob.y;
        *dy_slot = dy.mul_add(dy, FIELD_EPS);
    }
}

#[inline]
#[must_use]
fn sample_row_field(prepared: &[PreparedBlob], row_dy_sq: &[f32], px: f32) -> f32 {
    let mut sum = 0.0_f32;
    for (blob, &dy_sq_eps) in prepared.iter().zip(row_dy_sq.iter()) {
        let dx = px - blob.x;
        sum += blob.r_sq / dx.mul_add(dx, dy_sq_eps);
    }
    sum
}

/// Evaluates the scalar metaball field `sum(r^2 / (dx^2 + dy^2 + eps))` at `(px, py)`.
/// Blobs with zero, negative, or non-finite radius/coordinates are skipped cleanly.
#[must_use]
pub fn sample_goo_field(blobs: &[GooBlob], px: f32, py: f32) -> f32 {
    if !px.is_finite() || !py.is_finite() {
        return 0.0;
    }
    let mut sum = 0.0_f32;
    for &blob in blobs {
        if let Some(p) = prepare_blob(blob) {
            let dx = px - p.x;
            let dy = py - p.y;
            let dist_sq = dx.mul_add(dx, dy.mul_add(dy, FIELD_EPS));
            sum += p.r_sq / dist_sq;
        }
    }
    sum
}

#[inline]
#[must_use]
fn smoothstep_band(field: f32, edge0: f32) -> f32 {
    let t = ((field - edge0) * INV_SMOOTHSTEP_BAND).clamp(0.0, 1.0);
    t * t * (-2.0_f32).mul_add(t, 3.0)
}

#[inline]
#[must_use]
fn field_to_alpha(field: f32, edge0: f32) -> u8 {
    let alpha_f = smoothstep_band(field, edge0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let alpha = (alpha_f * 255.0).round().clamp(0.0, 255.0) as u8;
    alpha
}

#[derive(Clone, Copy)]
struct ActiveBounds {
    row_start: usize,
    row_end: usize,
    col_start: usize,
    col_end: usize,
}

/// Computes a conservative pixel bounding box outside which the total metaball field is
/// mathematically guaranteed to stay below `edge0` (hence exact alpha = 0).
#[must_use]
fn compute_active_bounds(
    prepared: &[PreparedBlob],
    width: usize,
    height: usize,
    edge0: f32,
) -> ActiveBounds {
    if edge0 <= 0.0 {
        return ActiveBounds {
            row_start: 0,
            row_end: height,
            col_start: 0,
            col_end: width,
        };
    }

    #[allow(clippy::cast_precision_loss)]
    let inv_per_blob_edge = (prepared.len() as f32) / edge0;
    #[allow(clippy::cast_precision_loss)]
    let wf = width as f32;
    #[allow(clippy::cast_precision_loss)]
    let hf = height as f32;

    let mut row_start = height;
    let mut row_end = 0_usize;
    let mut col_start = width;
    let mut col_end = 0_usize;

    for blob in prepared {
        let max_dist_sq = blob.r_sq * inv_per_blob_edge - FIELD_EPS;
        if max_dist_sq <= 0.0 {
            continue;
        }
        let reach = max_dist_sq.sqrt();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let c0 = (((blob.x - reach) * wf).floor().max(0.0) as usize).saturating_sub(1);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let c1 = (((blob.x + reach) * wf).ceil().max(0.0) as usize)
            .saturating_add(1)
            .min(width);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let r0 = (((blob.y - reach) * hf).floor().max(0.0) as usize).saturating_sub(1);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let r1 = (((blob.y + reach) * hf).ceil().max(0.0) as usize)
            .saturating_add(1)
            .min(height);
        row_start = row_start.min(r0);
        row_end = row_end.max(r1);
        col_start = col_start.min(c0);
        col_end = col_end.max(c1);
    }

    if row_start >= row_end || col_start >= col_end {
        ActiveBounds {
            row_start: 0,
            row_end: 0,
            col_start: 0,
            col_end: 0,
        }
    } else {
        ActiveBounds {
            row_start,
            row_end,
            col_start,
            col_end,
        }
    }
}

fn rasterize_prepared_mask(
    prepared: &[PreparedBlob],
    row_dy_sq: &mut [f32],
    width: usize,
    height: usize,
    edge0: f32,
    tint_rgb: [u8; 3],
    pixels: &mut [[u8; 4]],
) {
    let transparent = [tint_rgb[0], tint_rgb[1], tint_rgb[2], 0];
    if prepared.is_empty() {
        let zero_alpha = field_to_alpha(0.0, edge0);
        pixels.fill([tint_rgb[0], tint_rgb[1], tint_rgb[2], zero_alpha]);
        return;
    }

    let bounds = compute_active_bounds(prepared, width, height, edge0);
    if bounds.row_start >= bounds.row_end || bounds.col_start >= bounds.col_end {
        pixels.fill(transparent);
        return;
    }

    #[allow(clippy::cast_precision_loss)]
    let inv_w = 1.0 / (width as f32);
    #[allow(clippy::cast_precision_loss)]
    let inv_h = 1.0 / (height as f32);

    for (y, row) in pixels.chunks_exact_mut(width).enumerate() {
        if y < bounds.row_start || y >= bounds.row_end {
            row.fill(transparent);
            continue;
        }
        #[allow(clippy::cast_precision_loss)]
        let py = (y as f32 + 0.5) * inv_h;
        precompute_row_dy_sq(prepared, py, row_dy_sq);
        row[..bounds.col_start].fill(transparent);
        row[bounds.col_end..].fill(transparent);
        for (offset, pixel) in row[bounds.col_start..bounds.col_end].iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let px = ((bounds.col_start + offset) as f32 + 0.5) * inv_w;
            let field = sample_row_field(prepared, row_dy_sq, px);
            *pixel = [
                tint_rgb[0],
                tint_rgb[1],
                tint_rgb[2],
                field_to_alpha(field, edge0),
            ];
        }
    }
}

/// Renders a smooth alpha mask of the metaball field into a reusable `rgba` buffer
/// (`width * height * 4` bytes) with zero per-frame heap allocations for up to 16 blobs.
pub fn rasterize_goo_mask(
    blobs: &[GooBlob],
    width: usize,
    height: usize,
    threshold: f32,
    tint_rgb: [u8; 3],
    out_rgba: &mut [u8],
) {
    let expected = width.saturating_mul(height).saturating_mul(4);
    if width == 0 || height == 0 || !threshold.is_finite() || out_rgba.len() < expected {
        return;
    }

    let mut stack_blobs = [PreparedBlob::default(); MAX_STACK_BLOBS];
    let mut heap_blobs = Vec::new();
    let prepared: &[PreparedBlob] = if blobs.len() <= MAX_STACK_BLOBS {
        let mut count = 0_usize;
        for &blob in blobs {
            if let Some(p) = prepare_blob(blob) {
                stack_blobs[count] = p;
                count += 1;
            }
        }
        &stack_blobs[..count]
    } else {
        fill_prepared_blobs(blobs, &mut heap_blobs);
        &heap_blobs
    };

    let edge0 = threshold - SMOOTHSTEP_HALF_BAND;
    let (pixels, _) = out_rgba[..expected].as_chunks_mut::<4>();
    let mut stack_dy_sq = [0.0_f32; MAX_STACK_BLOBS];
    let mut heap_dy_sq = Vec::new();
    let row_dy_sq: &mut [f32] = if prepared.len() <= MAX_STACK_BLOBS {
        &mut stack_dy_sq[..prepared.len()]
    } else {
        heap_dy_sq.resize(prepared.len(), 0.0);
        &mut heap_dy_sq
    };

    rasterize_prepared_mask(prepared, row_dy_sq, width, height, edge0, tint_rgb, pixels);
}

/// Evaluates the scalar metaball field across a `width * height` grid directly into a
/// caller-owned flat `f32` buffer, returning the number of cells written (`0` if the
/// buffer is undersized or a dimension is zero).
pub fn evaluate_into(
    blobs: &[GooBlob],
    width: usize,
    height: usize,
    out_field: &mut [f32],
) -> usize {
    let expected = width.saturating_mul(height);
    if width == 0 || height == 0 || out_field.len() < expected {
        return 0;
    }

    let mut stack_blobs = [PreparedBlob::default(); MAX_STACK_BLOBS];
    let mut heap_blobs = Vec::new();
    let prepared: &[PreparedBlob] = if blobs.len() <= MAX_STACK_BLOBS {
        let mut count = 0_usize;
        for &blob in blobs {
            if let Some(p) = prepare_blob(blob) {
                stack_blobs[count] = p;
                count += 1;
            }
        }
        &stack_blobs[..count]
    } else {
        fill_prepared_blobs(blobs, &mut heap_blobs);
        &heap_blobs
    };

    let mut stack_dy_sq = [0.0_f32; MAX_STACK_BLOBS];
    let mut heap_dy_sq = Vec::new();
    let row_dy_sq: &mut [f32] = if prepared.len() <= MAX_STACK_BLOBS {
        &mut stack_dy_sq[..prepared.len()]
    } else {
        heap_dy_sq.resize(prepared.len(), 0.0);
        &mut heap_dy_sq
    };

    evaluate_prepared_field_into(
        prepared,
        row_dy_sq,
        width,
        height,
        &mut out_field[..expected],
    );
    expected
}

fn evaluate_prepared_field_into(
    prepared: &[PreparedBlob],
    row_dy_sq: &mut [f32],
    width: usize,
    height: usize,
    out_field: &mut [f32],
) {
    if prepared.is_empty() {
        out_field.fill(0.0);
        return;
    }
    #[allow(clippy::cast_precision_loss)]
    let inv_w = 1.0 / (width as f32);
    #[allow(clippy::cast_precision_loss)]
    let inv_h = 1.0 / (height as f32);

    for (y, row) in out_field.chunks_exact_mut(width).enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let py = (y as f32 + 0.5) * inv_h;
        precompute_row_dy_sq(prepared, py, row_dy_sq);
        for (x, cell) in row.iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let px = (x as f32 + 0.5) * inv_w;
            *cell = sample_row_field(prepared, row_dy_sq, px);
        }
    }
}

/// Reusable scratch evaluator that eliminates per-frame `Vec` allocations even for
/// scenes with more than 16 metaballs.
#[derive(Debug, Clone, Default)]
pub struct GooRasterizer {
    prepared: Vec<PreparedBlob>,
    row_dy_sq: Vec<f32>,
}

impl GooRasterizer {
    /// Creates a rasterizer with preallocated scratch buffers for `blob_capacity` blobs.
    #[must_use]
    pub fn with_blob_capacity(blob_capacity: usize) -> Self {
        Self {
            prepared: Vec::with_capacity(blob_capacity),
            row_dy_sq: Vec::with_capacity(blob_capacity),
        }
    }

    fn prepare_scratch(&mut self, blobs: &[GooBlob]) {
        fill_prepared_blobs(blobs, &mut self.prepared);
        self.row_dy_sq.resize(self.prepared.len(), 0.0);
    }

    /// Evaluates the scalar metaball field into a reusable flat `out_field` slice.
    pub fn evaluate_into(
        &mut self,
        blobs: &[GooBlob],
        width: usize,
        height: usize,
        out_field: &mut [f32],
    ) -> usize {
        let expected = width.saturating_mul(height);
        if width == 0 || height == 0 || out_field.len() < expected {
            return 0;
        }
        self.prepare_scratch(blobs);
        evaluate_prepared_field_into(
            &self.prepared,
            &mut self.row_dy_sq,
            width,
            height,
            &mut out_field[..expected],
        );
        expected
    }

    /// Rasterizes the metaball RGBA mask into a reusable `out_rgba` slice with zero
    /// per-frame allocations once blob capacity is established.
    pub fn rasterize_into(
        &mut self,
        blobs: &[GooBlob],
        width: usize,
        height: usize,
        threshold: f32,
        tint_rgb: [u8; 3],
        out_rgba: &mut [u8],
    ) {
        let expected = width.saturating_mul(height).saturating_mul(4);
        if width == 0 || height == 0 || !threshold.is_finite() || out_rgba.len() < expected {
            return;
        }
        self.prepare_scratch(blobs);
        let edge0 = threshold - SMOOTHSTEP_HALF_BAND;
        let (pixels, _) = out_rgba[..expected].as_chunks_mut::<4>();
        rasterize_prepared_mask(
            &self.prepared,
            &mut self.row_dy_sq,
            width,
            height,
            edge0,
            tint_rgb,
            pixels,
        );
    }
}

/// Liquid bridge formed when two metaballs merge at their midpoint above a threshold.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GooConnector {
    pub a: usize,
    pub b: usize,
    pub mid_x: f32,
    pub mid_y: f32,
    pub strength: f32,
}

/// Returns `true` when `a` and `b` bridge at their midpoint under `threshold`,
/// comparing squared distances directly without calling `sqrt`.
#[must_use]
pub fn blobs_connect(a: GooBlob, b: GooBlob, threshold: f32) -> bool {
    if !threshold.is_finite() {
        return false;
    }
    let (Some(pa), Some(pb)) = (prepare_blob(a), prepare_blob(b)) else {
        return false;
    };
    if threshold <= 0.0 {
        return true;
    }
    let dx = pb.x - pa.x;
    let dy = pb.y - pa.y;
    let dist_sq = dx.mul_add(dx, dy * dy);
    let mid_denom = dist_sq.mul_add(0.25, FIELD_EPS);
    (pa.r_sq + pb.r_sq) >= threshold * mid_denom
}

/// Finds all metaball pairs that form a liquid connector bridge at their midpoint,
/// writing into a reusable `out` buffer using squared-distance comparisons (zero `sqrt` calls).
pub fn solve_goo_connectors(blobs: &[GooBlob], threshold: f32, out: &mut Vec<GooConnector>) {
    out.clear();
    if blobs.len() < 2 || !threshold.is_finite() {
        return;
    }

    // Store (original_index, PreparedBlob) so indices remain aligned with `blobs`.
    let mut valid: Vec<(usize, PreparedBlob)> = Vec::with_capacity(blobs.len());
    for (idx, &blob) in blobs.iter().enumerate() {
        if let Some(p) = prepare_blob(blob) {
            valid.push((idx, p));
        }
    }
    if valid.len() < 2 {
        return;
    }

    for i in 0..valid.len() {
        let (idx_a, pa) = valid[i];
        for &(idx_b, pb) in &valid[i + 1..] {
            let dx = pb.x - pa.x;
            let dy = pb.y - pa.y;
            let dist_sq = dx.mul_add(dx, dy * dy);
            let mid_denom = dist_sq.mul_add(0.25, FIELD_EPS);
            let r_sum = pa.r_sq + pb.r_sq;
            if threshold <= 0.0 || r_sum >= threshold * mid_denom {
                out.push(GooConnector {
                    a: idx_a,
                    b: idx_b,
                    mid_x: f32::midpoint(pa.x, pb.x),
                    mid_y: f32::midpoint(pa.y, pb.y),
                    strength: r_sum / mid_denom,
                });
            }
        }
    }
}

/// Converts a `#rrggbb` hex swatch into normalized `[r, g, b]` GPU shader uniforms,
/// returning a neutral `[0.5, 0.5, 0.5]` fallback on malformed or non-ASCII inputs.
#[must_use]
pub fn hex_to_uniform_rgb(hex: &str) -> [f32; 3] {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 || !clean.is_ascii() {
        return NEUTRAL_FALLBACK_RGB;
    }
    let Ok(r) = u8::from_str_radix(&clean[0..2], 16) else {
        return NEUTRAL_FALLBACK_RGB;
    };
    let Ok(g) = u8::from_str_radix(&clean[2..4], 16) else {
        return NEUTRAL_FALLBACK_RGB;
    };
    let Ok(b) = u8::from_str_radix(&clean[4..6], 16) else {
        return NEUTRAL_FALLBACK_RGB;
    };
    [
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference_rasterize(
        blobs: &[GooBlob],
        width: usize,
        height: usize,
        threshold: f32,
        tint_rgb: [u8; 3],
    ) -> Vec<u8> {
        let mut out = vec![0_u8; width * height * 4];
        #[allow(clippy::cast_precision_loss)]
        let inv_w = 1.0 / (width as f32);
        #[allow(clippy::cast_precision_loss)]
        let inv_h = 1.0 / (height as f32);
        let edge0 = threshold - 0.12;
        let edge1 = threshold + 0.12;
        for y in 0..height {
            #[allow(clippy::cast_precision_loss)]
            let py = (y as f32 + 0.5) * inv_h;
            for x in 0..width {
                #[allow(clippy::cast_precision_loss)]
                let px = (x as f32 + 0.5) * inv_w;
                let field = sample_goo_field(blobs, px, py);
                let t = ((field - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
                let alpha_f = t * t * (3.0 - 2.0 * t);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let alpha = (alpha_f * 255.0).round().clamp(0.0, 255.0) as u8;
                let idx = (y * width + x) * 4;
                out[idx] = tint_rgb[0];
                out[idx + 1] = tint_rgb[1];
                out[idx + 2] = tint_rgb[2];
                out[idx + 3] = alpha;
            }
        }
        out
    }

    #[test]
    fn goo_connector_solver_matches_midpoint_field_without_sqrt() {
        let blobs = [
            GooBlob {
                x: 0.2,
                y: 0.5,
                radius: 0.2,
            },
            GooBlob {
                x: 0.45,
                y: 0.5,
                radius: 0.2,
            },
            GooBlob {
                x: 0.9,
                y: 0.9,
                radius: 0.1,
            },
            GooBlob {
                x: f32::NAN,
                y: 0.5,
                radius: 0.2,
            },
        ];

        let threshold = 2.0_f32;
        assert!(blobs_connect(blobs[0], blobs[1], threshold));
        assert!(!blobs_connect(blobs[0], blobs[2], threshold));
        assert!(!blobs_connect(blobs[0], blobs[3], threshold));

        let mut connectors = Vec::with_capacity(8);
        let initial_ptr = connectors.as_ptr();
        solve_goo_connectors(&blobs, threshold, &mut connectors);
        assert_eq!(connectors.len(), 1);
        assert_eq!(connectors[0].a, 0);
        assert_eq!(connectors[0].b, 1);
        assert!((connectors[0].mid_x - 0.325).abs() < 1e-6);
        assert!((connectors[0].mid_y - 0.5).abs() < 1e-6);
        let expected_strength = sample_goo_field(&[blobs[0], blobs[1]], 0.325, 0.5);
        assert!((connectors[0].strength - expected_strength).abs() < 1e-4);

        // Re-running reuses capacity without reallocating.
        solve_goo_connectors(&blobs, threshold, &mut connectors);
        assert_eq!(connectors.as_ptr(), initial_ptr);
        assert_eq!(connectors.len(), 1);
    }

    #[test]
    fn evaluate_into_and_rasterizer_reuse_buffers_with_exact_parity() {
        let blobs: Vec<GooBlob> = (0_u16..24)
            .map(|i| GooBlob {
                x: f32::from((i * 17) % 100) / 100.0,
                y: f32::from((i * 23) % 100) / 100.0,
                radius: 0.07,
            })
            .collect();

        let mut short_field = vec![0.0_f32; 15];
        assert_eq!(evaluate_into(&blobs, 4, 4, &mut short_field), 0);

        let mut field = vec![0.0_f32; 12 * 10];
        let written = evaluate_into(&blobs, 12, 10, &mut field);
        assert_eq!(written, 120);
        for y in 0..10 {
            for x in 0..12 {
                #[allow(clippy::cast_precision_loss)]
                let expected =
                    sample_goo_field(&blobs, (x as f32 + 0.5) / 12.0, (y as f32 + 0.5) / 10.0);
                assert!((field[y * 12 + x] - expected).abs() <= 1e-4 * expected.max(1.0));
            }
        }

        let mut rasterizer = GooRasterizer::with_blob_capacity(24);
        let prep_ptr = rasterizer.prepared.as_ptr();
        let dy_ptr = rasterizer.row_dy_sq.as_ptr();

        let mut field_reuse = vec![0.0_f32; 12 * 10];
        let mut rgba_reuse = vec![0_u8; 16 * 16 * 4];
        let mut rgba_direct = vec![0_u8; 16 * 16 * 4];
        rasterize_goo_mask(&blobs, 16, 16, 1.1, [180, 90, 50], &mut rgba_direct);

        for _ in 0..5 {
            assert_eq!(
                rasterizer.evaluate_into(&blobs, 12, 10, &mut field_reuse),
                120
            );
            assert_eq!(field_reuse, field);
            rasterizer.rasterize_into(&blobs, 16, 16, 1.1, [180, 90, 50], &mut rgba_reuse);
            assert_eq!(rgba_reuse, rgba_direct);
            assert_eq!(rasterizer.prepared.as_ptr(), prep_ptr);
            assert_eq!(rasterizer.row_dy_sq.as_ptr(), dy_ptr);
        }
    }

    #[test]
    fn bounding_box_culling_is_bit_exact_for_sparse_edge_and_negative_thresholds() {
        let cases: &[(&[GooBlob], f32)] = &[
            (
                &[GooBlob {
                    x: 0.15,
                    y: 0.2,
                    radius: 0.08,
                }],
                1.0,
            ),
            (
                &[
                    GooBlob {
                        x: 0.05,
                        y: 0.05,
                        radius: 0.1,
                    },
                    GooBlob {
                        x: 0.95,
                        y: 0.92,
                        radius: 0.09,
                    },
                ],
                1.4,
            ),
            (
                &[GooBlob {
                    x: 0.5,
                    y: 0.5,
                    radius: 0.001,
                }],
                50.0,
            ),
            (
                &[GooBlob {
                    x: 0.5,
                    y: 0.5,
                    radius: 0.15,
                }],
                0.05,
            ),
        ];

        for &(blobs, threshold) in cases {
            let mut actual = vec![0_u8; 32 * 24 * 4];
            rasterize_goo_mask(blobs, 32, 24, threshold, [200, 120, 80], &mut actual);
            let expected = reference_rasterize(blobs, 32, 24, threshold, [200, 120, 80]);
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn row_precomputed_dy_sq_matches_reference_on_nonsquare_and_many_blobs() {
        let many_blobs: Vec<GooBlob> = (0_u16..20)
            .map(|i| GooBlob {
                x: f32::from((i * 19) % 100) / 100.0,
                y: f32::from((i * 31) % 100) / 100.0,
                radius: 0.06 + f32::from(i % 4) * 0.015,
            })
            .collect();
        let mut actual = vec![0_u8; 29 * 17 * 4];
        rasterize_goo_mask(&many_blobs, 29, 17, 1.2, [90, 140, 200], &mut actual);
        let expected = reference_rasterize(&many_blobs, 29, 17, 1.2, [90, 140, 200]);
        assert_eq!(actual, expected);
    }

    #[test]
    fn hoisted_rasterize_matches_reference_pixel_for_pixel() {
        let blobs = [
            GooBlob {
                x: 0.3,
                y: 0.4,
                radius: 0.2,
            },
            GooBlob {
                x: 0.7,
                y: 0.65,
                radius: 0.18,
            },
            GooBlob {
                x: f32::NAN,
                y: 0.5,
                radius: 0.2,
            },
            GooBlob {
                x: 0.2,
                y: 0.2,
                radius: -0.1,
            },
        ];
        let mut actual = vec![0_u8; 24 * 24 * 4];
        rasterize_goo_mask(&blobs, 24, 24, 1.0, [210, 110, 60], &mut actual);
        let expected = reference_rasterize(&blobs, 24, 24, 1.0, [210, 110, 60]);
        assert_eq!(actual, expected);
    }

    #[test]
    fn metaball_field_peaks_at_blob_center_and_rasterizes_cleanly() {
        let blobs = [GooBlob {
            x: 0.5,
            y: 0.5,
            radius: 0.25,
        }];
        let center = sample_goo_field(&blobs, 0.5, 0.5);
        let corner = sample_goo_field(&blobs, 0.0, 0.0);
        assert!(center > corner * 10.0);

        let mut rgba = vec![0_u8; 16 * 16 * 4];
        rasterize_goo_mask(&blobs, 16, 16, 1.0, [210, 110, 60], &mut rgba);
        // Center pixel (8, 8) must be opaque; corner pixel (0, 0) must be transparent.
        assert_eq!(rgba[(8 * 16 + 8) * 4 + 3], 255);
        assert_eq!(rgba[3], 0);
    }

    #[test]
    fn converts_hex_swatches_to_gpu_uniforms() {
        let rgb = hex_to_uniform_rgb("#ff8000");
        assert!((rgb[0] - 1.0).abs() < 1e-4);
        assert!((rgb[1] - (128.0 / 255.0)).abs() < 1e-4);
        assert!(rgb[2].abs() < 1e-4);
    }

    #[test]
    fn handles_invalid_hex_strings_and_zero_radius_metaballs_without_nan() {
        for bad in ["", "#fff", "#zzzzzz", "#ffZZZZ", "a😀b", "ééé"] {
            assert_eq!(hex_to_uniform_rgb(bad), NEUTRAL_FALLBACK_RGB);
        }

        let degenerate = [
            GooBlob {
                x: 0.5,
                y: 0.5,
                radius: 0.0,
            },
            GooBlob {
                x: 0.5,
                y: 0.5,
                radius: -0.2,
            },
            GooBlob {
                x: f32::NAN,
                y: 0.5,
                radius: 0.3,
            },
        ];
        let val = sample_goo_field(&degenerate, 0.5, 0.5);
        assert!(val.is_finite());
        assert!((val - 0.0).abs() < f32::EPSILON);

        let mut rgba = vec![0_u8; 8 * 8 * 4];
        rasterize_goo_mask(&degenerate, 8, 8, 1.0, [100, 120, 140], &mut rgba);
        assert!(rgba.as_chunks::<4>().0.iter().all(|px| px[3] == 0));
    }
}
