use crate::MediaError;
use fast_image_resize as fir;
use image::{DynamicImage, GenericImageView, ImageFormat, RgbaImage};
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
    let rgba = img.to_rgba8();
    let dst_rgba = if dst_w == src_w && dst_h == src_h {
        rgba
    } else {
        let src_image =
            fir::images::Image::from_vec_u8(src_w, src_h, rgba.into_raw(), fir::PixelType::U8x4)
                .map_err(|e| MediaError::Resize(e.to_string()))?;

        let mut dst_image = fir::images::Image::new(dst_w, dst_h, fir::PixelType::U8x4);
        let mut resizer = fir::Resizer::new();
        let options = fir::ResizeOptions::new()
            .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::CatmullRom));
        resizer
            .resize(&src_image, &mut dst_image, Some(&options))
            .map_err(|e| MediaError::Resize(e.to_string()))?;

        RgbaImage::from_raw(dst_w, dst_h, dst_image.into_vec())
            .ok_or(MediaError::InvalidDimensions)?
    };

    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(dst_rgba).write_to(&mut out, ImageFormat::Png)?;
    Ok(ThumbnailOutput {
        bytes: out.into_inner(),
        width: dst_w,
        height: dst_h,
        source_width: src_w,
        source_height: src_h,
    })
}

fn fit_within(w: u32, h: u32, max_edge: u32) -> (u32, u32) {
    let longest = w.max(h);
    if longest <= max_edge {
        return (w, h);
    }
    let scaled_w =
        ((u64::from(w) * u64::from(max_edge) + u64::from(longest / 2)) / u64::from(longest)).max(1);
    let scaled_h =
        ((u64::from(h) * u64::from(max_edge) + u64::from(longest / 2)) / u64::from(longest)).max(1);
    (
        u32::try_from(scaled_w).unwrap_or(max_edge),
        u32::try_from(scaled_h).unwrap_or(max_edge),
    )
}
