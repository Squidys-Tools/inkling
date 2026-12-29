use crate::MediaError;
use fast_image_resize as fir;
use image::metadata::Orientation;
use image::{
    DynamicImage, GenericImageView, ImageDecoder, ImageFormat, ImageReader, Limits, RgbImage,
    RgbaImage,
};
use std::io::Cursor;

/// Maximum dimension (width or height) for generated card thumbnails.
pub const DEFAULT_THUMBNAIL_MAX_EDGE: u32 = 640;
/// Maximum raw input image size accepted for decoding (64 MiB).
pub const MAX_IMAGE_INPUT_BYTES: usize = 64 * 1024 * 1024;
/// Maximum total decoded pixel count allowed before full image decoding (100 MP).
pub const MAX_IMAGE_PIXELS: u64 = 100_000_000;
/// Maximum single edge dimension allowed in image headers.
pub const MAX_IMAGE_DIMENSION: u32 = 32_768;

/// Encoded thumbnail image together with source and output dimensions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThumbnailOutput {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub source_width: u32,
    pub source_height: u32,
}

/// Validates that raw image bytes are non-empty and within `MAX_IMAGE_INPUT_BYTES`.
pub(crate) const fn validate_input_bytes(raw_bytes: &[u8]) -> Result<(), MediaError> {
    if raw_bytes.is_empty() {
        return Err(MediaError::EmptyInput);
    }
    if raw_bytes.len() > MAX_IMAGE_INPUT_BYTES {
        return Err(MediaError::InputTooLarge {
            size: raw_bytes.len(),
            limit: MAX_IMAGE_INPUT_BYTES,
        });
    }
    Ok(())
}

/// Validates that image dimensions are non-zero and within pixel/edge safety bounds.
pub(crate) fn validate_dimensions(width: u32, height: u32) -> Result<(), MediaError> {
    if width == 0 || height == 0 {
        return Err(MediaError::InvalidDimensions);
    }
    let pixels =
        u64::from(width)
            .checked_mul(u64::from(height))
            .ok_or(MediaError::DimensionsTooLarge {
                width,
                height,
                max_pixels: MAX_IMAGE_PIXELS,
            })?;
    if width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION || pixels > MAX_IMAGE_PIXELS {
        return Err(MediaError::DimensionsTooLarge {
            width,
            height,
            max_pixels: MAX_IMAGE_PIXELS,
        });
    }
    Ok(())
}

#[must_use]
fn decoder_limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
    limits.max_alloc = Some(MAX_IMAGE_PIXELS.saturating_mul(4));
    limits
}

/// Inspects only the image header to verify dimensions against `MAX_IMAGE_PIXELS`
/// before allocating a full pixel buffer.
pub fn check_image_dimensions(raw_bytes: &[u8]) -> Result<(u32, u32), MediaError> {
    validate_input_bytes(raw_bytes)?;
    let reader = ImageReader::new(Cursor::new(raw_bytes))
        .with_guessed_format()
        .map_err(image::ImageError::IoError)?;
    let (width, height) = reader.into_dimensions()?;
    validate_dimensions(width, height)?;
    Ok((width, height))
}

/// The width and height a picture is shown at, read from its header. A phone
/// photo stored sideways reports them swapped.
pub fn oriented_dimensions(raw_bytes: &[u8]) -> Result<(u32, u32), MediaError> {
    let (width, height) = check_image_dimensions(raw_bytes)?;
    let orientation = ImageReader::new(Cursor::new(raw_bytes))
        .with_guessed_format()
        .map_err(image::ImageError::IoError)?
        .into_decoder()?
        .orientation()?;
    Ok(match orientation {
        Orientation::Rotate90
        | Orientation::Rotate270
        | Orientation::Rotate90FlipH
        | Orientation::Rotate270FlipH => (height, width),
        _ => (width, height),
    })
}

/// Decodes an image the right way up, after checking header dimensions against
/// decompression-bomb limits.
pub fn decode_image_checked(raw_bytes: &[u8]) -> Result<DynamicImage, MediaError> {
    let _ = check_image_dimensions(raw_bytes)?;
    let mut reader = ImageReader::new(Cursor::new(raw_bytes))
        .with_guessed_format()
        .map_err(image::ImageError::IoError)?;
    reader.limits(decoder_limits());
    let mut decoder = reader.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

/// The middle of a picture as an `edge` square of RGB bytes, the right way up.
///
/// # Errors
/// Returns [`MediaError`] if the picture cannot be decoded.
pub fn center_square(raw_bytes: &[u8], edge: u32) -> Result<Vec<u8>, MediaError> {
    validate_input_bytes(raw_bytes)?;
    Ok(decode_image_checked(raw_bytes)?
        .resize_to_fill(edge, edge, image::imageops::FilterType::CatmullRom)
        .into_rgb8()
        .into_raw())
}

/// Decodes an image and produces a SIMD-resized PNG thumbnail preserving aspect ratio.
pub fn generate_thumbnail(raw_bytes: &[u8], max_edge: u32) -> Result<ThumbnailOutput, MediaError> {
    validate_input_bytes(raw_bytes)?;
    if max_edge == 0 {
        return Err(MediaError::InvalidDimensions);
    }
    let img = decode_image_checked(raw_bytes)?;
    resize_to_thumbnail(&img, max_edge)
}

/// Resizes an already-decoded `DynamicImage` using SIMD `fast_image_resize`.
pub fn resize_to_thumbnail(
    img: &DynamicImage,
    max_edge: u32,
) -> Result<ThumbnailOutput, MediaError> {
    let (src_w, src_h) = img.dimensions();
    validate_dimensions(src_w, src_h)?;
    if max_edge == 0 {
        return Err(MediaError::InvalidDimensions);
    }

    let (dst_w, dst_h) = fit_within(src_w, src_h, max_edge.min(MAX_IMAGE_DIMENSION));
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
    let scaled_w = (w as u64).saturating_mul(max_u64).saturating_add(half) / denom;
    let scaled_h = (h as u64).saturating_mul(max_u64).saturating_add(half) / denom;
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

    fn crc32_ieee(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFF_u32;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                if crc & 1 != 0 {
                    crc = (crc >> 1) ^ 0xEDB8_8320;
                } else {
                    crc >>= 1;
                }
            }
        }
        !crc
    }

    fn forged_png_header(width: u32, height: u32) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        let img = RgbaImage::from_pixel(1, 1, Rgba([1, 2, 3, 255]));
        DynamicImage::ImageRgba8(img)
            .write_to(&mut buf, ImageFormat::Png)
            .expect("encode base png");
        let mut png = buf.into_inner();
        png[16..20].copy_from_slice(&width.to_be_bytes());
        png[20..24].copy_from_slice(&height.to_be_bytes());
        let crc = crc32_ieee(&png[12..29]);
        png[29..33].copy_from_slice(&crc.to_be_bytes());
        png
    }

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

    #[test]
    fn blocks_decompression_bomb_png_headers_before_full_decode() {
        let bomb = forged_png_header(20_000, 20_000);
        assert!(matches!(
            check_image_dimensions(&bomb),
            Err(MediaError::DimensionsTooLarge {
                width: 20_000,
                height: 20_000,
                max_pixels: MAX_IMAGE_PIXELS,
            })
        ));
        assert!(matches!(
            generate_thumbnail(&bomb, 300),
            Err(MediaError::DimensionsTooLarge { .. })
        ));

        let extreme_edge = forged_png_header(MAX_IMAGE_DIMENSION + 1, 2);
        assert!(matches!(
            check_image_dimensions(&extreme_edge),
            Err(MediaError::DimensionsTooLarge { .. })
        ));
    }

    #[test]
    fn rejects_oversized_input_and_zero_or_overflowing_dimensions() {
        let oversized = vec![0u8; MAX_IMAGE_INPUT_BYTES + 1];
        assert!(matches!(
            generate_thumbnail(&oversized, 300),
            Err(MediaError::InputTooLarge { .. })
        ));
        assert!(matches!(
            validate_dimensions(0, 100),
            Err(MediaError::InvalidDimensions)
        ));
        assert!(matches!(
            validate_dimensions(100, 0),
            Err(MediaError::InvalidDimensions)
        ));
        assert!(matches!(
            validate_dimensions(u32::MAX, u32::MAX),
            Err(MediaError::DimensionsTooLarge { .. })
        ));

        let empty_img = DynamicImage::ImageRgba8(RgbaImage::new(0, 0));
        assert!(matches!(
            resize_to_thumbnail(&empty_img, 300),
            Err(MediaError::InvalidDimensions)
        ));
        let valid_img = DynamicImage::ImageRgb8(RgbImage::from_pixel(32, 32, Rgb([1, 2, 3])));
        assert!(matches!(
            resize_to_thumbnail(&valid_img, 0),
            Err(MediaError::InvalidDimensions)
        ));
        assert_eq!(fit_within(u32::MAX, 100, u32::MAX), (u32::MAX, 100));
    }
}
