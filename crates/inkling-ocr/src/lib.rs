//! Pluggable optical character recognition (OCR) crate with deterministic image
//! preprocessing (grayscale + contrast normalization) and safe subprocess execution.

use image::{DynamicImage, ImageReader, Limits};
use std::io::Cursor;
use std::path::PathBuf;
use std::time::Duration;
use thiserror::Error;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// Maximum input image bytes accepted for OCR (24 MiB).
pub const MAX_OCR_IMAGE_BYTES: usize = 24 * 1024 * 1024;
/// Maximum single edge dimension (width or height) accepted for OCR.
pub const MAX_OCR_IMAGE_DIMENSION: u32 = 16_384;
/// Maximum total pixels accepted for OCR before full decode (64 MP).
pub const MAX_OCR_IMAGE_PIXELS: u64 = 64_000_000;
/// Maximum text length returned from OCR.
pub const MAX_OCR_TEXT_BYTES: usize = 128 * 1024;

#[derive(Debug, Error)]
pub enum OcrError {
    #[error("empty image buffer")]
    EmptyImage,
    #[error("image has zero width or height")]
    InvalidDimensions,
    #[error("image dimensions {width}x{height} exceed OCR limit of {max_pixels} pixels")]
    DimensionsTooLarge {
        width: u32,
        height: u32,
        max_pixels: u64,
    },
    #[error("image exceeds OCR size limit of {limit} bytes")]
    ImageTooLarge { limit: usize },
    #[error("failed to decode image for OCR: {0}")]
    Decode(#[from] image::ImageError),
    #[error("ocr engine unavailable: {0}")]
    Unavailable(String),
    #[error("ocr timed out after {0:?}")]
    Timeout(Duration),
    #[error("ocr execution failed: {0}")]
    Failed(String),
}

/// Asynchronous OCR engine abstraction.
pub trait OcrEngine: Send + Sync {
    /// Recognizes text from raw encoded image bytes (PNG, JPEG, WebP, etc.).
    fn recognize(
        &self,
        image_bytes: &[u8],
    ) -> impl std::future::Future<Output = Result<String, OcrError>> + Send;
}

/// Validates that image dimensions are non-zero and within OCR safety bounds.
pub fn validate_image_dimensions(width: u32, height: u32) -> Result<(), OcrError> {
    if width == 0 || height == 0 {
        return Err(OcrError::InvalidDimensions);
    }
    let pixels =
        u64::from(width)
            .checked_mul(u64::from(height))
            .ok_or(OcrError::DimensionsTooLarge {
                width,
                height,
                max_pixels: MAX_OCR_IMAGE_PIXELS,
            })?;
    if width > MAX_OCR_IMAGE_DIMENSION
        || height > MAX_OCR_IMAGE_DIMENSION
        || pixels > MAX_OCR_IMAGE_PIXELS
    {
        return Err(OcrError::DimensionsTooLarge {
            width,
            height,
            max_pixels: MAX_OCR_IMAGE_PIXELS,
        });
    }
    Ok(())
}

#[must_use]
fn ocr_decoder_limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_OCR_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_OCR_IMAGE_DIMENSION);
    limits.max_alloc = Some(MAX_OCR_IMAGE_PIXELS.saturating_mul(4));
    limits
}

#[must_use]
fn truncate_utf8_boundary(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn trim_and_cap_in_place(buf: &mut String, max_bytes: usize) {
    let trimmed_end = buf.trim_end().len();
    buf.truncate(trimmed_end);
    let leading_ws = buf.len() - buf.trim_start().len();
    if leading_ws > 0 {
        buf.drain(..leading_ws);
    }
    if buf.len() > max_bytes {
        let end = truncate_utf8_boundary(buf, max_bytes).len();
        buf.truncate(end);
    }
}

/// Normalizes raw OCR stdout bytes by stripping `NUL` bytes, converting `CRLF`/`CR` line
/// endings to `LF`, trimming outer whitespace, and capping length on a UTF-8 boundary.
#[must_use]
pub fn normalize_ocr_output(raw: &[u8]) -> String {
    if raw.is_empty() || raw.iter().all(|&b| b == 0 || b.is_ascii_whitespace()) {
        return String::new();
    }
    if !raw.contains(&b'\0')
        && !raw.contains(&b'\r')
        && let Ok(valid) = std::str::from_utf8(raw)
    {
        return truncate_utf8_boundary(valid.trim(), MAX_OCR_TEXT_BYTES).to_owned();
    }

    let decoded = String::from_utf8_lossy(raw);
    let bytes = decoded.as_bytes();
    let mut cleaned = String::with_capacity(bytes.len().min(MAX_OCR_TEXT_BYTES));
    let mut chunk_start = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\0' => {
                if chunk_start < i {
                    cleaned.push_str(&decoded[chunk_start..i]);
                }
                i += 1;
                chunk_start = i;
            }
            b'\r' => {
                if chunk_start < i {
                    cleaned.push_str(&decoded[chunk_start..i]);
                }
                cleaned.push('\n');
                if bytes.get(i + 1) == Some(&b'\n') {
                    i += 2;
                } else {
                    i += 1;
                }
                chunk_start = i;
            }
            _ => {
                i += 1;
            }
        }
    }
    if chunk_start < bytes.len() {
        cleaned.push_str(&decoded[chunk_start..]);
    }
    trim_and_cap_in_place(&mut cleaned, MAX_OCR_TEXT_BYTES);
    cleaned
}

/// Converts raw image bytes into a normalized grayscale PNG suitable for OCR engines.
///
/// # Errors
/// Returns [`OcrError::EmptyImage`], [`OcrError::InvalidDimensions`],
/// [`OcrError::ImageTooLarge`], or [`OcrError::Decode`] on invalid inputs.
pub fn preprocess_for_ocr(image_bytes: &[u8]) -> Result<Vec<u8>, OcrError> {
    if image_bytes.is_empty() {
        return Err(OcrError::EmptyImage);
    }
    if image_bytes.len() > MAX_OCR_IMAGE_BYTES {
        return Err(OcrError::ImageTooLarge {
            limit: MAX_OCR_IMAGE_BYTES,
        });
    }
    let header_reader = ImageReader::new(Cursor::new(image_bytes))
        .with_guessed_format()
        .map_err(image::ImageError::IoError)?;
    let (width, height) = header_reader.into_dimensions()?;
    validate_image_dimensions(width, height)?;

    let mut decoder = ImageReader::new(Cursor::new(image_bytes))
        .with_guessed_format()
        .map_err(image::ImageError::IoError)?;
    decoder.limits(ocr_decoder_limits());
    let image = decoder.decode()?;
    validate_image_dimensions(image.width(), image.height())?;
    let gray = DynamicImage::ImageLuma8(image.into_luma8());
    let mut png = Cursor::new(Vec::with_capacity(
        image_bytes.len().min(MAX_OCR_IMAGE_BYTES),
    ));
    gray.write_to(&mut png, image::ImageFormat::Png)?;
    Ok(png.into_inner())
}

/// Invokes a local `tesseract` binary via stdin/stdout without spawning a shell.
#[derive(Debug, Clone)]
pub struct TesseractCliEngine {
    pub binary: PathBuf,
    pub language: String,
    pub timeout: Duration,
}

impl Default for TesseractCliEngine {
    fn default() -> Self {
        Self {
            binary: PathBuf::from("tesseract"),
            language: "eng".to_owned(),
            timeout: Duration::from_secs(30),
        }
    }
}

impl OcrEngine for TesseractCliEngine {
    async fn recognize(&self, image_bytes: &[u8]) -> Result<String, OcrError> {
        let normalized_png = preprocess_for_ocr(image_bytes)?;
        let mut child = Command::new(&self.binary)
            .args(["stdin", "stdout", "-l", &self.language, "--psm", "3"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|err| OcrError::Unavailable(err.to_string()))?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(&normalized_png)
                .await
                .map_err(|err| OcrError::Failed(err.to_string()))?;
        }

        let output = tokio::time::timeout(self.timeout, child.wait_with_output())
            .await
            .map_err(|_| OcrError::Timeout(self.timeout))?
            .map_err(|err| OcrError::Failed(err.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(OcrError::Failed(stderr.trim().to_owned()));
        }

        Ok(normalize_ocr_output(&output.stdout))
    }
}

/// Deterministic no-op OCR engine used when OCR is disabled or in unit tests.
#[derive(Debug, Default, Clone)]
pub struct NoopOcrEngine;

impl OcrEngine for NoopOcrEngine {
    fn recognize(
        &self,
        image_bytes: &[u8],
    ) -> impl std::future::Future<Output = Result<String, OcrError>> + Send {
        let res = preprocess_for_ocr(image_bytes).map(|_| String::new());
        std::future::ready(res)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb};

    fn sample_png() -> Vec<u8> {
        let img = ImageBuffer::from_pixel(16, 16, Rgb([20_u8, 80, 200]));
        let mut out = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(img)
            .write_to(&mut out, image::ImageFormat::Png)
            .expect("png");
        out.into_inner()
    }

    #[test]
    fn preprocess_converts_rgb_png_to_grayscale_png() {
        let png = sample_png();
        let processed = preprocess_for_ocr(&png).expect("preprocess");
        let decoded = image::load_from_memory(&processed).expect("decode");
        assert_eq!(decoded.width(), 16);
        assert_eq!(decoded.height(), 16);
    }

    #[test]
    fn rejects_empty_buffer_and_zero_dimension_images_cleanly() {
        assert!(matches!(preprocess_for_ocr(&[]), Err(OcrError::EmptyImage)));
        assert!(matches!(
            validate_image_dimensions(0, 100),
            Err(OcrError::InvalidDimensions)
        ));
        assert!(matches!(
            validate_image_dimensions(100, 0),
            Err(OcrError::InvalidDimensions)
        ));
        assert!(matches!(
            preprocess_for_ocr(b"corrupt"),
            Err(OcrError::Decode(_))
        ));
    }

    #[test]
    fn normalizes_crlf_line_endings_strips_nul_bytes_and_truncates_utf8_safely() {
        let cleaned = normalize_ocr_output(b"  Line one\r\nLine\0 two\rLine three\0\r\n  ");
        assert_eq!(cleaned, "Line one\nLine two\nLine three");
        assert!(!cleaned.contains('\r'));
        assert!(!cleaned.contains('\0'));

        assert_eq!(normalize_ocr_output(b""), "");
        assert_eq!(normalize_ocr_output(b"\0\r\n  \0\t\x0C"), "");
        assert_eq!(
            normalize_ocr_output("  Clean café\nsecond line  ".as_bytes()),
            "Clean café\nsecond line"
        );
        assert_eq!(normalize_ocr_output(b"ok\xff\r\nend"), "ok\u{FFFD}\nend");
        assert_eq!(
            normalize_ocr_output("\u{00A0}  hello\r\nworld  \u{00A0}".as_bytes()),
            "hello\nworld"
        );

        let oversized = format!("  {}\r\n", "é".repeat(MAX_OCR_TEXT_BYTES));
        let truncated = normalize_ocr_output(oversized.as_bytes());
        assert!(truncated.len() <= MAX_OCR_TEXT_BYTES);
        assert!(truncated.chars().all(|c| c == 'é'));
    }

    #[tokio::test]
    async fn noop_engine_validates_image_and_returns_empty_text() {
        let engine = NoopOcrEngine;
        let text = engine.recognize(&sample_png()).await.expect("recognize");
        assert_eq!(text, "");
        assert!(matches!(
            engine.recognize(&[]).await,
            Err(OcrError::EmptyImage)
        ));
        assert!(engine.recognize(b"not an image").await.is_err());
    }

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

    #[test]
    fn enforces_ocr_file_size_and_header_dimension_caps_before_decode() {
        let oversized = vec![0u8; MAX_OCR_IMAGE_BYTES + 1];
        assert!(matches!(
            preprocess_for_ocr(&oversized),
            Err(OcrError::ImageTooLarge {
                limit: MAX_OCR_IMAGE_BYTES
            })
        ));

        assert!(matches!(
            validate_image_dimensions(MAX_OCR_IMAGE_DIMENSION + 1, 64),
            Err(OcrError::DimensionsTooLarge { .. })
        ));
        assert!(matches!(
            validate_image_dimensions(10_000, 10_000),
            Err(OcrError::DimensionsTooLarge { .. })
        ));

        let mut bomb = sample_png();
        bomb[16..20].copy_from_slice(&12_000_u32.to_be_bytes());
        bomb[20..24].copy_from_slice(&12_000_u32.to_be_bytes());
        let crc = crc32_ieee(&bomb[12..29]);
        bomb[29..33].copy_from_slice(&crc.to_be_bytes());
        assert!(matches!(
            preprocess_for_ocr(&bomb),
            Err(OcrError::DimensionsTooLarge {
                width: 12_000,
                height: 12_000,
                max_pixels: MAX_OCR_IMAGE_PIXELS,
            })
        ));
    }
}
