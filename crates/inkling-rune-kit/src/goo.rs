//! Native liquid-goo progress bar widget backed directly by `inkling-goo-wasm` (`rlib`).

use inkling_goo_wasm::{GOO_HEIGHT, paint_goo_alpha_into};
use rune::{Color, El, Pixels, el};

/// Rasterizes Inkling's metaball goo progress strip into RGBA `Pixels`.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn goo_progress_pixels(width: u32, seconds: f64, progress: f64, tint: Color) -> Pixels {
    let width_px = width.max(16);
    let height_px = GOO_HEIGHT;
    let mut rgba = vec![0_u8; (width_px as usize) * (height_px as usize) * 4];
    let front = progress.clamp(0.0, 1.0) * f64::from(width_px);
    let _ = paint_goo_alpha_into(width_px, seconds, front, &mut rgba);

    let red = (tint.r.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
    let green = (tint.g.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
    let blue = (tint.b.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
    for px in rgba.as_chunks_mut::<4>().0 {
        px[0] = red;
        px[1] = green;
        px[2] = blue;
    }
    Pixels::from_rgba(width_px, height_px, rgba)
}

/// Renders the animated liquid-goo progress bar element at `width_pts x height_pts`.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn goo_progress_el(
    width_pts: f32,
    height_pts: f32,
    seconds: f64,
    progress: f64,
    tint: Color,
) -> El {
    let px_w = (width_pts.round().max(32.0) as u32).min(512);
    let px = goo_progress_pixels(px_w, seconds, progress, tint);
    el().pixels(&px).size(width_pts, height_pts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::{InklingThemeMode, tokens_for};

    #[test]
    fn goo_progress_pixels_fills_behind_front_and_clears_ahead() {
        let tokens = tokens_for(InklingThemeMode::Dark);
        let px = goo_progress_pixels(160, 1.2, 0.5, tokens.ink);
        assert_eq!(px.size(), (160, GOO_HEIGHT));
        let data = px.rgba();
        let row_mid = (GOO_HEIGHT as usize / 2) * 160 * 4;
        assert_eq!(data[row_mid + 4 * 4 + 3], 255);
        assert_eq!(data[row_mid + 150 * 4 + 3], 0);
    }
}
