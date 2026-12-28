use image::DynamicImage;
use image::imageops::{self, FilterType};

const HASH_WIDTH: u32 = 9;
const HASH_HEIGHT: u32 = 8;

/// 64-bit perceptual difference hash (`dHash`) for fast duplicate image detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImageHash(pub u64);

impl ImageHash {
    /// Computes an 8x8 horizontal-gradient `dHash` over a 9x8 luma thumbnail.
    #[must_use]
    pub fn compute(img: &DynamicImage) -> Self {
        let luma = sample_luma_grid(img);
        Self(hash_luma_grid(&luma))
    }

    /// Returns the Hamming distance (`0..=64`) between two perceptual hashes.
    #[must_use]
    pub const fn hamming_distance(self, other: Self) -> u32 {
        (self.0 ^ other.0).count_ones()
    }

    #[must_use]
    pub const fn to_le_bytes(self) -> [u8; 8] {
        self.0.to_le_bytes()
    }

    #[must_use]
    pub const fn from_le_bytes(bytes: [u8; 8]) -> Self {
        Self(u64::from_le_bytes(bytes))
    }
}

/// Exact integer fixed-point sRGB luminance matching `image`'s BT.709 coefficients
/// (`2126*R + 7152*G + 722*B) / 10_000`.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
const fn rgb_to_luma_u8(r: u8, g: u8, b: u8) -> u8 {
    ((2126 * (r as u32) + 7152 * (g as u32) + 722 * (b as u32)) / 10_000) as u8
}

fn sample_luma_grid(img: &DynamicImage) -> [u8; 72] {
    let mut grid = [0u8; 72];
    match img {
        DynamicImage::ImageLuma8(luma) => {
            let resized = imageops::resize(luma, HASH_WIDTH, HASH_HEIGHT, FilterType::Triangle);
            grid.copy_from_slice(&resized.as_raw()[..72]);
        }
        DynamicImage::ImageLumaA8(luma_a) => {
            let resized = imageops::resize(luma_a, HASH_WIDTH, HASH_HEIGHT, FilterType::Triangle);
            let (pixels, _) = resized.as_raw().as_chunks::<2>();
            for (dst, px) in grid.iter_mut().zip(pixels) {
                *dst = px[0];
            }
        }
        DynamicImage::ImageRgb8(rgb) => {
            let resized = imageops::resize(rgb, HASH_WIDTH, HASH_HEIGHT, FilterType::Triangle);
            let (pixels, _) = resized.as_raw().as_chunks::<3>();
            for (dst, &[r, g, b]) in grid.iter_mut().zip(pixels) {
                *dst = rgb_to_luma_u8(r, g, b);
            }
        }
        DynamicImage::ImageRgba8(rgba) => {
            let resized = imageops::resize(rgba, HASH_WIDTH, HASH_HEIGHT, FilterType::Triangle);
            let (pixels, _) = resized.as_raw().as_chunks::<4>();
            for (dst, &[r, g, b, _]) in grid.iter_mut().zip(pixels) {
                *dst = rgb_to_luma_u8(r, g, b);
            }
        }
        other => {
            let resized = other
                .resize_exact(HASH_WIDTH, HASH_HEIGHT, FilterType::Triangle)
                .to_luma8();
            grid.copy_from_slice(&resized.as_raw()[..72]);
        }
    }
    grid
}

fn hash_luma_grid(grid: &[u8; 72]) -> u64 {
    let mut bits = 0u64;
    let mut bit_idx = 0u32;
    let (rows, _) = grid.as_chunks::<9>();
    for row in rows {
        for x in 0..8 {
            if row[x] > row[x + 1] {
                bits |= 1u64 << bit_idx;
            }
            bit_idx += 1;
        }
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GrayAlphaImage, GrayImage, Luma, LumaA, Pixel, Rgb, RgbImage, Rgba, RgbaImage};

    fn reference_dhash(img: &DynamicImage) -> ImageHash {
        let gray = img
            .resize_exact(HASH_WIDTH, HASH_HEIGHT, FilterType::Triangle)
            .to_luma8();
        let mut bits = 0u64;
        let mut bit_idx = 0u32;
        for y in 0..8 {
            for x in 0..8 {
                if gray.get_pixel(x, y).0[0] > gray.get_pixel(x + 1, y).0[0] {
                    bits |= 1u64 << bit_idx;
                }
                bit_idx += 1;
            }
        }
        ImageHash(bits)
    }

    #[test]
    fn matches_reference_dhash_across_native_pixel_formats() {
        let mut luma = GrayImage::new(32, 24);
        let mut luma_a = GrayAlphaImage::new(32, 24);
        let mut rgb = RgbImage::new(32, 24);
        let mut rgba = RgbaImage::new(32, 24);

        for y in 0..24 {
            for x in 0..32 {
                let r = u8::try_from((x * 7 + y * 3) % 256).unwrap_or(0);
                let g = u8::try_from((x * 5 + y * 11) % 256).unwrap_or(0);
                let b = u8::try_from((x * 13 + y * 2) % 256).unwrap_or(0);
                luma.put_pixel(x, y, Luma([r]));
                luma_a.put_pixel(x, y, LumaA([r, 255]));
                rgb.put_pixel(x, y, Rgb([r, g, b]));
                rgba.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }

        for img in [
            DynamicImage::ImageLuma8(luma),
            DynamicImage::ImageLumaA8(luma_a),
            DynamicImage::ImageRgb8(rgb),
            DynamicImage::ImageRgba8(rgba),
        ] {
            assert_eq!(ImageHash::compute(&img), reference_dhash(&img));
        }
    }

    #[test]
    fn fixed_point_rgb_to_luma_matches_image_crate_exactly() {
        for r in (0..=255u8).step_by(17) {
            for g in (0..=255u8).step_by(17) {
                for b in (0..=255u8).step_by(17) {
                    assert_eq!(rgb_to_luma_u8(r, g, b), Rgb([r, g, b]).to_luma().0[0]);
                }
            }
        }
    }
}
