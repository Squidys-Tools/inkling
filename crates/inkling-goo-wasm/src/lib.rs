//! Rust/WASM metaball goo-liquid field and cover-gradient shader evaluator,
//! offloading per-pixel CPU fallback & GPU uniform computation off the UI main thread.

use serde::{Deserialize, Serialize};

const NEUTRAL_FALLBACK_RGB: [f32; 3] = [0.5, 0.5, 0.5];

/// One metaball blob in normalized `[0, 1]` surface coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GooBlob {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

/// Evaluates the scalar metaball field `sum(r^2 / (dx^2 + dy^2 + eps))` at `(px, py)`.
/// Blobs with zero, negative, or non-finite radius/coordinates are skipped cleanly.
#[must_use]
pub fn sample_goo_field(blobs: &[GooBlob], px: f32, py: f32) -> f32 {
    if !px.is_finite() || !py.is_finite() {
        return 0.0;
    }
    let mut sum = 0.0_f32;
    for blob in blobs {
        if !blob.radius.is_finite()
            || blob.radius <= 0.0
            || !blob.x.is_finite()
            || !blob.y.is_finite()
        {
            continue;
        }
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
    if width == 0 || height == 0 || !threshold.is_finite() || out_rgba.len() < expected {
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
