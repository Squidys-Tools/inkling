use crate::MediaError;
use fast_image_resize as fir;
use image::{DynamicImage, GenericImageView, ImageFormat, RgbImage, RgbaImage};
use std::io::Cursor;

/// Maximum dimension (width or height) for generated card thumbnails.
pub const DEFAULT_THUMBNAIL_MAX_EDGE: u32 = 640;

/// Encoded thumbnail image together with source and output dimensions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThumbnailOutput {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub source_width: u32,
    pub source_height: u32,
}

/// Decodes an image and produces a SIMD-resized PNG thumbnail preserving aspect ratio.
pub fn generate_thumbnail(raw_bytes: &[u8], max_edge: u32) -> Result<ThumbnailOutput, MediaError> {
    if raw_bytes.is_empty() {
        return Err(MediaError::EmptyInput);
    }
    let img = image::load_from_memory(raw_bytes)?;
    resize_to_thumbnail(&img, max_edge)
}

/// Resizes an already-decoded `DynamicImage` using SIMD `fast_image_resize`.
pub fn resize_to_thumbnail(
    img: &DynamicImage,
    max_edge: u32,
) -> Result<ThumbnailOutput, MediaError> {
    let (src_w, src_h) = img.dimensions();
    if src_w == 0 || src_h == 0 {
        return Err(MediaError::InvalidDimensions);
    }

    let (dst_w, dst_h) = fit_within(src_w, src_h, max_edge.max(1));
    let mut out = Cursor::new(Vec::with_capacity(estimated_png_capacity(dst_w, dst_h)));
    if dst_w == src_w && dst_h == src_h {
        img.write_to(&mut out, ImageFormat::Png)?;
        return Ok(ThumbnailOutput {
            bytes: out.into_inner(),
            width: dst_w,
            height: dst_h,
            source_width: src_w,
            source_height: src_h,
        });
    }

    let options = fir::ResizeOptions::new()
        .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::CatmullRom));
    let mut resizer = fir::Resizer::new();

    match img {
        DynamicImage::ImageRgb8(rgb) => {
            let src_image =
                fir::images::ImageRef::new(src_w, src_h, rgb.as_raw(), fir::PixelType::U8x3)
                    .map_err(|e| MediaError::Resize(e.to_string()))?;
            let mut dst_image = fir::images::Image::new(dst_w, dst_h, fir::PixelType::U8x3);
            resizer
                .resize(&src_image, &mut dst_image, Some(&options))
                .map_err(|e| MediaError::Resize(e.to_string()))?;
            let dst_rgb = RgbImage::from_raw(dst_w, dst_h, dst_image.into_vec())
                .ok_or(MediaError::InvalidDimensions)?;
            DynamicImage::ImageRgb8(dst_rgb).write_to(&mut out, ImageFormat::Png)?;
        }
        DynamicImage::ImageRgba8(rgba) => {
            let src_image =
                fir::images::ImageRef::new(src_w, src_h, rgba.as_raw(), fir::PixelType::U8x4)
                    .map_err(|e| MediaError::Resize(e.to_string()))?;
            let mut dst_image = fir::images::Image::new(dst_w, dst_h, fir::PixelType::U8x4);
            resizer
                .resize(&src_image, &mut dst_image, Some(&options))
                .map_err(|e| MediaError::Resize(e.to_string()))?;
            let dst_rgba = RgbaImage::from_raw(dst_w, dst_h, dst_image.into_vec())
                .ok_or(MediaError::InvalidDimensions)?;
            DynamicImage::ImageRgba8(dst_rgba).write_to(&mut out, ImageFormat::Png)?;
        }
        other => {
            let rgba = other.to_rgba8();
            let src_image = fir::images::Image::from_vec_u8(
                src_w,
                src_h,
                rgba.into_raw(),
                fir::PixelType::U8x4,
            )
            .map_err(|e| MediaError::Resize(e.to_string()))?;
            let mut dst_image = fir::images::Image::new(dst_w, dst_h, fir::PixelType::U8x4);
            resizer
                .resize(&src_image, &mut dst_image, Some(&options))
                .map_err(|e| MediaError::Resize(e.to_string()))?;
            let dst_rgba = RgbaImage::from_raw(dst_w, dst_h, dst_image.into_vec())
                .ok_or(MediaError::InvalidDimensions)?;
            DynamicImage::ImageRgba8(dst_rgba).write_to(&mut out, ImageFormat::Png)?;
        }
    }

    Ok(ThumbnailOutput {
        bytes: out.into_inner(),
        width: dst_w,
        height: dst_h,
        source_width: src_w,
        source_height: src_h,
    })
}

#[must_use]
const fn estimated_png_capacity(width: u32, height: u32) -> usize {
    let pixels = (width as usize).saturating_mul(height as usize);
    let estimate = pixels / 2 + 256;
    if estimate > 256 * 1024 {
        256 * 1024
    } else {
        estimate
    }
}

#[must_use]
#[allow(clippy::cast_possible_truncation)]
const fn fit_within(w: u32, h: u32, max_edge: u32) -> (u32, u32) {
    let longest = if w >= h { w } else { h };
    if longest <= max_edge {
        return (w, h);
    }
    if w == h {
        return (max_edge, max_edge);
    }
    let half = (longest / 2) as u64;
    let denom = longest as u64;
    let max_u64 = max_edge as u64;
    let scaled_w = ((w as u64) * max_u64 + half) / denom;
    let scaled_h = ((h as u64) * max_u64 + half) / denom;
    let out_w = if scaled_w == 0 {
        1
    } else if scaled_w > max_u64 {
        max_edge
    } else {
        scaled_w as u32
    };
    let out_h = if scaled_h == 0 {
        1
    } else if scaled_h > max_u64 {
        max_edge
    } else {
        scaled_h as u32
    };
    (out_w, out_h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage, Rgba};

    #[test]
    fn fast_paths_images_already_within_target_dimensions() {
        let rgb = DynamicImage::ImageRgb8(RgbImage::from_pixel(120, 80, Rgb([10, 140, 220])));
        let thumb = resize_to_thumbnail(&rgb, 300).expect("rgb fast path");
        assert_eq!(thumb.source_width, 120);
        assert_eq!(thumb.source_height, 80);
        assert_eq!(thumb.width, 120);
        assert_eq!(thumb.height, 80);
        let decoded = image::load_from_memory(&thumb.bytes).expect("valid png");
        assert_eq!(decoded.dimensions(), (120, 80));
        assert_eq!(decoded.to_rgb8().get_pixel(0, 0).0, [10, 140, 220]);

        let exact =
            DynamicImage::ImageRgba8(RgbaImage::from_pixel(300, 200, Rgba([50, 60, 70, 200])));
        let exact_thumb = resize_to_thumbnail(&exact, 300).expect("exact fit fast path");
        assert_eq!(exact_thumb.width, 300);
        assert_eq!(exact_thumb.height, 200);
        let decoded_exact = image::load_from_memory(&exact_thumb.bytes).expect("valid png");
        assert_eq!(
            decoded_exact.to_rgba8().get_pixel(0, 0).0,
            [50, 60, 70, 200]
        );
    }

    #[test]
    fn resizes_rgb_and_rgba_directly_and_computes_exact_aspect_dimensions() {
        assert_eq!(fit_within(1200, 600, 300), (300, 150));
        assert_eq!(fit_within(800, 800, 256), (256, 256));
        assert_eq!(fit_within(100, 50, 300), (100, 50));
        assert_eq!(fit_within(4000, 2, 300), (300, 1));
        assert_eq!(fit_within(2, 4000, 300), (1, 300));

        let rgb = DynamicImage::ImageRgb8(RgbImage::from_pixel(640, 320, Rgb([20, 180, 90])));
        let opaque_thumb = resize_to_thumbnail(&rgb, 160).expect("rgb resize");
        assert_eq!((opaque_thumb.width, opaque_thumb.height), (160, 80));
        let decoded_opaque = image::load_from_memory(&opaque_thumb.bytes).expect("valid png");
        assert_eq!(decoded_opaque.dimensions(), (160, 80));

        let rgba =
            DynamicImage::ImageRgba8(RgbaImage::from_pixel(400, 400, Rgba([180, 40, 200, 190])));
        let alpha_thumb = resize_to_thumbnail(&rgba, 100).expect("rgba resize");
        assert_eq!((alpha_thumb.width, alpha_thumb.height), (100, 100));
        let decoded_alpha = image::load_from_memory(&alpha_thumb.bytes).expect("valid png");
        assert_eq!(decoded_alpha.dimensions(), (100, 100));
    }
}
