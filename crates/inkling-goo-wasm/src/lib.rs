//! Rust/WASM metaball goo-liquid field and cover-gradient shader evaluator,
//! offloading per-pixel CPU fallback & GPU uniform computation off the UI main thread.

use serde::{Deserialize, Serialize};

/// One metaball blob in normalized `[0, 1]` surface coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GooBlob {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

/// Evaluates the scalar metaball field `sum(r^2 / (dx^2 + dy^2 + eps))` at `(px, py)`.
#[must_use]
pub fn sample_goo_field(blobs: &[GooBlob], px: f32, py: f32) -> f32 {
    let mut sum = 0.0_f32;
    for blob in blobs {
        let dx = px - blob.x;
        let dy = py - blob.y;
        let dist_sq = dx * dx + dy * dy + 1e-4;
        sum += (blob.radius * blob.radius) / dist_sq;
    }
    sum
}

/// Renders a smooth alpha mask of the metaball field into a reusable `rgba` buffer
/// (`width * height * 4` bytes) with zero per-frame heap allocations.
pub fn rasterize_goo_mask(
    blobs: &[GooBlob],
    width: usize,
    height: usize,
    threshold: f32,
    tint_rgb: [u8; 3],
    out_rgba: &mut [u8],
) {
    let expected = width.saturating_mul(height).saturating_mul(4);
    if width == 0 || height == 0 || out_rgba.len() < expected {
        return;
    }
    #[allow(clippy::cast_precision_loss)]
    let inv_w = 1.0 / (width as f32);
    #[allow(clippy::cast_precision_loss)]
    let inv_h = 1.0 / (height as f32);

    for y in 0..height {
        #[allow(clippy::cast_precision_loss)]
        let py = (y as f32 + 0.5) * inv_h;
        for x in 0..width {
            #[allow(clippy::cast_precision_loss)]
            let px = (x as f32 + 0.5) * inv_w;
            let field = sample_goo_field(blobs, px, py);
            let alpha_f = smoothstep(threshold - 0.12, threshold + 0.12, field);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let alpha = (alpha_f * 255.0).round().clamp(0.0, 255.0) as u8;
            let idx = (y * width + x) * 4;
            out_rgba[idx] = tint_rgb[0];
            out_rgba[idx + 1] = tint_rgb[1];
            out_rgba[idx + 2] = tint_rgb[2];
            out_rgba[idx + 3] = alpha;
        }
    }
}

/// Converts a `#rrggbb` hex swatch into normalized linear-ish `[r, g, b]` GPU shader uniforms.
#[must_use]
pub fn hex_to_uniform_rgb(hex: &str) -> [f32; 3] {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return [0.5, 0.5, 0.5];
    }
    let parse = |range: std::ops::Range<usize>| -> f32 {
        u8::from_str_radix(&clean[range], 16).map_or(0.5, |v| f32::from(v) / 255.0)
    };
    [parse(0..2), parse(2..4), parse(4..6)]
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() <= f32::EPSILON {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
