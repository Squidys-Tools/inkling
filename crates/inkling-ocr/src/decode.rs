//! Image dimension guardrails, alpha compositing onto white, and bounded decoding for OCR.

use super::{
    LEAST_SHORT_EDGE, MAX_OCR_IMAGE_BYTES, MAX_OCR_IMAGE_DIMENSION, MAX_OCR_IMAGE_PIXELS,
    MOST_READ_PIXELS, OcrError,
};
use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, Rgb, RgbImage, RgbaImage};
use std::io::Cursor;

/// Validates that image dimensions are non-zero and within OCR safety bounds.
pub fn validate_image_dimensions(width: u32, height: u32) -> Result<(), OcrError> {
    if width == 0 || height == 0 {
        return Err(OcrError::InvalidDimensions);
    }
    if width > MAX_OCR_IMAGE_DIMENSION
        || height > MAX_OCR_IMAGE_DIMENSION
        || u64::from(width) * u64::from(height) > MAX_OCR_IMAGE_PIXELS
    {
        return Err(OcrError::DimensionsTooLarge {
            width,
            height,
            max_pixels: MAX_OCR_IMAGE_PIXELS,
        });
    }
    Ok(())
}

/// The size a picture is read at.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
pub(super) fn read_size(width: u32, height: u32) -> (u32, u32) {
    let pixels = u64::from(width) * u64::from(height);
    if pixels <= MOST_READ_PIXELS {
        return (width, height);
    }
    let by_area = (MOST_READ_PIXELS as f64 / pixels as f64).sqrt();
    let by_edge = f64::from(LEAST_SHORT_EDGE) / f64::from(width.min(height));
    let scale = by_area.max(by_edge).min(1.0);
    (
        ((f64::from(width) * scale) as u32).max(1),
        ((f64::from(height) * scale) as u32).max(1),
    )
}

/// Black text on a clear background reads as black on black unless the
/// background is filled in.
fn on_white(image: &RgbaImage) -> RgbImage {
    RgbImage::from_fn(image.width(), image.height(), |x, y| {
        let [red, green, blue, alpha] = image.get_pixel(x, y).0;
        let alpha = u32::from(alpha);
        Rgb([red, green, blue].map(|color| {
            let shown = (u32::from(color) * alpha + 255 * (255 - alpha)) / 255;
            u8::try_from(shown).unwrap_or(u8::MAX)
        }))
    })
}

/// Decodes a picture the right way up, in colour, after checking its size.
///
/// # Errors
/// Returns [`OcrError`] for an empty, oversized or undecodable picture.
pub fn decode_for_ocr(image_bytes: &[u8]) -> Result<RgbImage, OcrError> {
    if image_bytes.is_empty() {
        return Err(OcrError::EmptyImage);
    }
    if image_bytes.len() > MAX_OCR_IMAGE_BYTES {
        return Err(OcrError::ImageTooLarge {
            limit: MAX_OCR_IMAGE_BYTES,
        });
    }
    let reader = || {
        ImageReader::new(Cursor::new(image_bytes))
            .with_guessed_format()
            .map_err(image::ImageError::IoError)
    };
    let (width, height) = reader()?.into_dimensions()?;
    validate_image_dimensions(width, height)?;

    let mut limited = reader()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_OCR_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_OCR_IMAGE_DIMENSION);
    limits.max_alloc = Some(MAX_OCR_IMAGE_PIXELS.saturating_mul(4));
    limited.limits(limits);
    let mut decoder = limited.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);

    let flat = if image.color().has_alpha() {
        on_white(&image.into_rgba8())
    } else {
        image.into_rgb8()
    };
    let (width, height) = read_size(flat.width(), flat.height());
    Ok(if (width, height) == flat.dimensions() {
        flat
    } else {
        imageops::resize(&flat, width, height, FilterType::Triangle)
    })
}
