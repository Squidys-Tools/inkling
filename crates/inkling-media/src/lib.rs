//! SIMD-accelerated image thumbnailing, dominant color palette extraction,
//! and perceptual `dHash` image deduplication.

pub mod fingerprint;
pub mod near;
pub mod palette;
pub mod thumbnail;

pub use fingerprint::ImageHash;
pub use palette::{ColorCoverage, analyze_colors, classify_rgb};
pub use thumbnail::{
    DEFAULT_THUMBNAIL_MAX_EDGE, MAX_IMAGE_DIMENSION, MAX_IMAGE_INPUT_BYTES, MAX_IMAGE_PIXELS,
    ThumbnailOutput, center_square, check_image_dimensions, decode_image_checked,
    generate_thumbnail, oriented_dimensions, resize_to_thumbnail,
};

use inkling_protocol::LibraryError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MediaError {
    #[error("empty image input")]
    EmptyInput,
    #[error("image input size {size} exceeds limit of {limit} bytes")]
    InputTooLarge { size: usize, limit: usize },
    #[error("unsupported or corrupt image: {0}")]
    Image(#[from] image::ImageError),
    #[error("image has zero width or height")]
    InvalidDimensions,
    #[error("image dimensions {width}x{height} exceed limit of {max_pixels} pixels")]
    DimensionsTooLarge {
        width: u32,
        height: u32,
        max_pixels: u64,
    },
    #[error("image resize failed: {0}")]
    Resize(String),
}

impl From<MediaError> for LibraryError {
    fn from(err: MediaError) -> Self {
        Self::unsupported_image(err.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;

    fn solid_png(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
        let img = RgbaImage::from_pixel(width, height, Rgba(rgba));
        let mut buf = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(img)
            .write_to(&mut buf, ImageFormat::Png)
            .expect("encode png");
        buf.into_inner()
    }

    #[test]
    fn generates_aspect_preserving_simd_thumbnail() {
        let png = solid_png(1200, 600, [30, 90, 220, 255]);
        let thumb = generate_thumbnail(&png, 300).expect("thumb");
        assert_eq!(thumb.source_width, 1200);
        assert_eq!(thumb.source_height, 600);
        assert_eq!(thumb.width, 300);
        assert_eq!(thumb.height, 150);
        assert!(thumb.bytes.len() > 16);
    }

    #[test]
    fn classifies_dominant_blue_color_and_computes_stable_dhash() {
        let blue =
            DynamicImage::ImageRgba8(RgbaImage::from_pixel(64, 64, Rgba([20, 80, 230, 255])));
        let (swatches, coverages) = analyze_colors(&blue, 4);
        assert_eq!(swatches.len(), 1);
        assert_eq!(coverages[0].family, "blue");
        assert!(coverages[0].coverage > 0.95);

        let mut grad_a = RgbaImage::new(64, 64);
        for (x, y, px) in grad_a.enumerate_pixels_mut() {
            let v = u8::try_from((x * 4).min(255)).unwrap_or(255);
            *px = Rgba([v, v, u8::try_from((y * 2).min(255)).unwrap_or(255), 255]);
        }
        let img_a = DynamicImage::ImageRgba8(grad_a);
        let img_b = img_a.resize_exact(32, 32, image::imageops::FilterType::CatmullRom);
        assert_eq!(
            ImageHash::compute(&img_a).hamming_distance(ImageHash::compute(&img_b)),
            0
        );
    }

    #[test]
    fn preserves_min_1px_dimension_on_extreme_aspect_ratios_and_rejects_empty_input() {
        assert!(matches!(
            generate_thumbnail(&[], 300),
            Err(MediaError::EmptyInput)
        ));

        let wide = solid_png(4000, 2, [200, 50, 50, 255]);
        let wide_thumb = generate_thumbnail(&wide, 300).expect("wide panorama thumb");
        assert_eq!(wide_thumb.width, 300);
        assert_eq!(wide_thumb.height, 1);
        assert!(wide_thumb.bytes.len() > 16);

        let tall = solid_png(2, 4000, [50, 200, 50, 255]);
        let tall_thumb = generate_thumbnail(&tall, 300).expect("tall banner thumb");
        assert_eq!(tall_thumb.width, 1);
        assert_eq!(tall_thumb.height, 300);
        assert!(tall_thumb.bytes.len() > 16);
    }

    #[test]
    fn classifies_near_neutral_grayscale_pixels_into_white_gray_and_black_families() {
        // Pure and near-neutral off-whites must classify as "white", not orange/yellow.
        assert_eq!(classify_rgb(255, 255, 255), "white");
        assert_eq!(classify_rgb(235, 228, 222), "white");
        assert_eq!(classify_rgb(228, 232, 236), "white");

        // Pure and slightly tinted mid/light grays must classify as "gray".
        assert_eq!(classify_rgb(128, 128, 128), "gray");
        assert_eq!(classify_rgb(210, 204, 198), "gray");
        assert_eq!(classify_rgb(130, 124, 120), "gray");

        // Pure black and near-black charcoal must classify as "black", not red/brown.
        assert_eq!(classify_rgb(0, 0, 0), "black");
        assert_eq!(classify_rgb(44, 34, 32), "black");
        assert_eq!(classify_rgb(35, 32, 30), "black");

        // Verify full image analysis preserves white/gray/black dominance.
        for (rgba, expected) in [
            ([235, 228, 222, 255], "white"),
            ([210, 204, 198, 255], "gray"),
            ([44, 34, 32, 255], "black"),
        ] {
            let img = DynamicImage::ImageRgba8(RgbaImage::from_pixel(32, 32, Rgba(rgba)));
            let (_, coverages) = analyze_colors(&img, 4);
            assert_eq!(coverages[0].family, expected, "rgba={rgba:?}");
            assert!(coverages[0].coverage > 0.95);
        }
    }
}
