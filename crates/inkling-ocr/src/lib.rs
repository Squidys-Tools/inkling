//! Optical character recognition that runs on this computer.
//!
//! [`OcrsEngine`] runs the `ocrs` text detection and recognition models. They are
//! pinned by revision and SHA-256 and downloaded once into the library's
//! `models/` directory. Nothing here touches the network except
//! [`OcrEngine::prepare`].

mod models;

use image::imageops::{self, FilterType};
use image::{DynamicImage, GrayImage, ImageDecoder, ImageReader, Limits, Luma, RgbaImage};
use ocrs::ImageSource;
use rten_imageproc::{RetrievalMode, RotatedRect, find_contours, min_area_rect, simplify_polygon};
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use thiserror::Error;

/// Maximum input image bytes accepted for OCR (64 MiB).
pub const MAX_OCR_IMAGE_BYTES: usize = 64 * 1024 * 1024;
/// Maximum single edge dimension (width or height) accepted for OCR.
pub const MAX_OCR_IMAGE_DIMENSION: u32 = 16_384;
/// Maximum total pixels accepted for OCR before full decode (64 MP).
pub const MAX_OCR_IMAGE_PIXELS: u64 = 64_000_000;
/// Maximum text length returned from OCR.
pub const MAX_OCR_TEXT_BYTES: usize = 128 * 1024;
/// Larger pictures are read at this size, to bound the time one takes.
const MOST_READ_PIXELS: u64 = 12_000_000;
/// A long page is never shrunk below this short edge, or its text is lost.
const LEAST_SHORT_EDGE: u32 = 1_000;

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
    #[error("text recognition model is not available: {0}")]
    Unavailable(String),
    #[error("ocr execution failed: {0}")]
    Failed(String),
}

impl OcrError {
    /// True for a picture that can never be read, so trying again is pointless.
    #[must_use]
    pub fn is_unreadable(&self) -> bool {
        !matches!(self, Self::Unavailable(_) | Self::Failed(_))
    }
}

pub type PrepareFuture<'a> =
    Pin<Box<dyn std::future::Future<Output = Result<(), OcrError>> + Send + 'a>>;

/// Reads the text in pictures.
pub trait OcrEngine: Send + Sync + std::fmt::Debug {
    /// Fetches whatever the engine needs before it can read, if it is missing.
    fn prepare(&self) -> PrepareFuture<'_> {
        Box::pin(async { Ok(()) })
    }

    /// The text in an encoded image (PNG, JPEG, WebP, etc.). Blocks while it reads.
    fn recognize(&self, image_bytes: &[u8]) -> Result<String, OcrError>;
}

/// Prepares `engine` and reads `image_bytes` off the async threads.
pub async fn read_text(
    engine: Arc<dyn OcrEngine>,
    image_bytes: Vec<u8>,
) -> Result<String, OcrError> {
    engine.prepare().await?;
    tokio::task::spawn_blocking(move || engine.recognize(&image_bytes))
        .await
        .map_err(|err| OcrError::Failed(err.to_string()))?
}

/// The `ocrs` models, loaded on first use.
pub struct OcrsEngine {
    directory: PathBuf,
    loaded: Mutex<Option<ocrs::OcrEngine>>,
}

impl std::fmt::Debug for OcrsEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OcrsEngine")
            .field("directory", &self.directory)
            .finish_non_exhaustive()
    }
}

impl OcrsEngine {
    /// `models_directory` is the library's `models/` directory. Creating this reads nothing.
    #[must_use]
    pub fn new(models_directory: &Path) -> Self {
        Self {
            directory: models_directory.join(models::DIRECTORY),
            loaded: Mutex::new(None),
        }
    }
}

impl OcrEngine for OcrsEngine {
    fn prepare(&self) -> PrepareFuture<'_> {
        Box::pin(models::fetch(&self.directory))
    }

    fn recognize(&self, image_bytes: &[u8]) -> Result<String, OcrError> {
        let image = decode_for_ocr(image_bytes)?;
        // A panic mid-read leaves an engine that can still be used.
        let mut loaded = self.loaded.lock().unwrap_or_else(PoisonError::into_inner);
        if loaded.is_none() {
            *loaded = Some(models::load(&self.directory)?);
        }
        let Some(engine) = loaded.as_ref() else {
            return Err(OcrError::Unavailable("not loaded".to_owned()));
        };
        read(engine, &image)
    }
}

fn failed(error: impl std::fmt::Display) -> OcrError {
    OcrError::Failed(error.to_string())
}

/// The detector shrinks what it is given to 600×800, so a large picture is
/// searched a tile at a time. Each pixel is judged by the one tile whose core
/// holds it, and the margin gives that tile the pixel's surroundings.
const CORE_WIDTH: u32 = 400;
const CORE_HEIGHT: u32 = 600;
const MARGIN: u32 = 100;

/// How likely to be text a pixel must be to belong to a word, and how sure the
/// detector must be of some pixel in it. These models score blank paper about
/// 0.2, which is where `ocrs` draws its own line, so words are cut out here.
const WORD_PIXEL: f32 = 0.5;
const SURE_PIXEL: f32 = 0.9;

struct Tile {
    /// What is searched: left, top, width, height.
    search: (u32, u32, u32, u32),
    /// The pixels kept: from and to, on each axis.
    across: (u32, u32),
    down: (u32, u32),
}

/// `length` cut into equal cores no longer than `core`: each core's start and end.
fn cores(length: u32, core: u32) -> impl Iterator<Item = (u32, u32)> {
    let count = length.div_ceil(core).max(1);
    let size = length.div_ceil(count);
    (0..count).map(move |index| (index * size, ((index + 1) * size).min(length)))
}

fn tiles(width: u32, height: u32) -> Vec<Tile> {
    let grown = |(from, to): (u32, u32), length: u32| {
        let start = from.saturating_sub(MARGIN);
        (start, (to + MARGIN).min(length) - start)
    };
    let mut tiles = Vec::new();
    for down in cores(height, CORE_HEIGHT) {
        for across in cores(width, CORE_WIDTH) {
            let (left, tile_width) = grown(across, width);
            let (top, tile_height) = grown(down, height);
            tiles.push(Tile {
                search: (left, top, tile_width, tile_height),
                across,
                down,
            });
        }
    }
    tiles
}

/// The words marked on a map of how likely each pixel is to be text.
#[allow(clippy::cast_sign_loss)]
fn words_in(scores: &NdTensor<f32, 2>) -> Vec<RotatedRect> {
    let mask = scores.map(|score| *score > WORD_PIXEL);
    find_contours(mask.view(), RetrievalMode::External)
        .iter()
        .filter_map(|outline| {
            let across = outline.iter().map(|p| p.x as usize);
            let down = outline.iter().map(|p| p.y as usize);
            let (left, right) = (across.clone().min()?, across.max()?);
            let (top, bottom) = (down.clone().min()?, down.max()?);
            // Speckled backgrounds make faint blobs; real words are certain somewhere.
            if !(top..=bottom).any(|y| (left..=right).any(|x| scores[[y, x]] > SURE_PIXEL)) {
                return None;
            }
            let points: Vec<_> = outline.iter().map(|p| p.to_f32()).collect();
            let mut word = min_area_rect(&simplify_polygon(&points, 2.))?;
            // The model marks a little inside each word's edges.
            word.resize(word.width() + 6., word.height() + 6.);
            (word.area() >= 100.).then_some(word)
        })
        .collect()
}

fn read(engine: &ocrs::OcrEngine, image: &GrayImage) -> Result<String, OcrError> {
    let input_of = |part: &GrayImage| {
        let source = ImageSource::from_bytes(part.as_raw(), part.dimensions()).map_err(failed)?;
        engine.prepare_input(source).map_err(failed)
    };
    let scores_of = |input: &ocrs::OcrInput| engine.detect_text_pixels(input).map_err(failed);
    let (width, height) = image.dimensions();
    let input = input_of(image)?;
    let tiles = tiles(width, height);
    // Letters too large for one tile are found by looking at the whole picture.
    let mut scores = if tiles.len() > 1 {
        scores_of(&input)?
    } else {
        NdTensor::zeros([height as usize, width as usize])
    };
    for tile in tiles {
        let (left, top, tile_width, tile_height) = tile.search;
        let part = imageops::crop_imm(image, left, top, tile_width, tile_height).to_image();
        let found = scores_of(&input_of(&part)?)?;
        for y in tile.down.0..tile.down.1 {
            for x in tile.across.0..tile.across.1 {
                let score = &mut scores[[y as usize, x as usize]];
                *score = score.max(found[[(y - top) as usize, (x - left) as usize]]);
            }
        }
    }
    let words = words_in(&scores);
    if words.is_empty() {
        return Ok(String::new());
    }
    let lines = engine.find_text_lines(&input, &words);
    let mut text = String::new();
    for line in engine.recognize_text(&input, &lines).map_err(failed)? {
        let Some(line) = line else { continue };
        let line = line.to_string();
        let line = line.trim();
        // A lone character is nearly always a mark mistaken for text.
        if line.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
            continue;
        }
        if text.len() + line.len() + 1 > MAX_OCR_TEXT_BYTES {
            break;
        }
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(line);
    }
    Ok(text)
}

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
fn read_size(width: u32, height: u32) -> (u32, u32) {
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
fn on_white(image: &RgbaImage) -> GrayImage {
    GrayImage::from_fn(image.width(), image.height(), |x, y| {
        let [red, green, blue, alpha] = image.get_pixel(x, y).0;
        let luma = (u32::from(red) * 299 + u32::from(green) * 587 + u32::from(blue) * 114) / 1000;
        let alpha = u32::from(alpha);
        let shown = (luma * alpha + 255 * (255 - alpha)) / 255;
        Luma([u8::try_from(shown).unwrap_or(u8::MAX)])
    })
}

/// Decodes a picture the right way up, in grey, after checking its size.
///
/// # Errors
/// Returns [`OcrError`] for an empty, oversized or undecodable picture.
pub fn decode_for_ocr(image_bytes: &[u8]) -> Result<GrayImage, OcrError> {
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

    let gray = if image.color().has_alpha() {
        on_white(&image.into_rgba8())
    } else {
        image.into_luma8()
    };
    let (width, height) = read_size(gray.width(), gray.height());
    Ok(if (width, height) == gray.dimensions() {
        gray
    } else {
        imageops::resize(&gray, width, height, FilterType::Triangle)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, ImageFormat, Rgba};

    fn png(image: &DynamicImage) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, ImageFormat::Png).expect("png");
        out.into_inner()
    }

    #[test]
    fn decodes_to_grey_with_clear_areas_filled_white() {
        let mut image = ImageBuffer::from_pixel(8, 4, Rgba([0_u8, 0, 0, 0]));
        image.put_pixel(1, 1, Rgba([0, 0, 0, 255]));
        let gray = decode_for_ocr(&png(&DynamicImage::ImageRgba8(image))).expect("decode");
        assert_eq!(gray.dimensions(), (8, 4));
        assert_eq!(gray.get_pixel(0, 0).0, [255]);
        assert_eq!(gray.get_pixel(1, 1).0, [0]);
    }

    fn crc32_ieee(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFF_u32;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    #[test]
    fn refuses_empty_corrupt_and_oversized_pictures_before_decoding_them() {
        assert!(matches!(decode_for_ocr(&[]), Err(OcrError::EmptyImage)));
        assert!(matches!(
            decode_for_ocr(b"corrupt"),
            Err(OcrError::Decode(_))
        ));
        assert!(matches!(
            decode_for_ocr(&vec![0; MAX_OCR_IMAGE_BYTES + 1]),
            Err(OcrError::ImageTooLarge { .. })
        ));
        assert!(matches!(
            validate_image_dimensions(0, 100),
            Err(OcrError::InvalidDimensions)
        ));
        assert!(matches!(
            validate_image_dimensions(MAX_OCR_IMAGE_DIMENSION + 1, 64),
            Err(OcrError::DimensionsTooLarge { .. })
        ));

        // A tiny file whose header claims a huge picture.
        let mut bomb = png(&DynamicImage::new_rgb8(16, 16));
        bomb[16..20].copy_from_slice(&12_000_u32.to_be_bytes());
        bomb[20..24].copy_from_slice(&12_000_u32.to_be_bytes());
        let crc = crc32_ieee(&bomb[12..29]);
        bomb[29..33].copy_from_slice(&crc.to_be_bytes());
        assert!(matches!(
            decode_for_ocr(&bomb),
            Err(OcrError::DimensionsTooLarge { width: 12_000, .. })
        ));
    }

    #[test]
    fn shrinks_large_pictures_but_keeps_long_pages_wide_enough_to_read() {
        assert_eq!(read_size(1_920, 1_080), (1_920, 1_080));
        let (width, height) = read_size(8_000, 6_000);
        assert!(u64::from(width) * u64::from(height) <= MOST_READ_PIXELS);
        // A long page stops shrinking at the narrowest width it can be read at.
        assert_eq!(read_size(1_200, 16_000), (1_000, 13_333));
        assert_eq!(read_size(1_000, 16_000), (1_000, 16_000));
    }

    #[test]
    fn every_pixel_of_a_picture_is_judged_by_one_tile_that_sees_around_it() {
        let (width, height) = (2_000, 3_500);
        let tiles = tiles(width, height);
        assert!(tiles.len() > 1);
        for x in (0..width).step_by(37) {
            for y in (0..height).step_by(41) {
                let owners: Vec<_> = tiles
                    .iter()
                    .filter(|t| {
                        (t.across.0..t.across.1).contains(&x) && (t.down.0..t.down.1).contains(&y)
                    })
                    .collect();
                assert_eq!(owners.len(), 1, "{x},{y}");
                let (left, top, tile_width, tile_height) = owners[0].search;
                // Small enough for the detector to take without shrinking it.
                assert!(tile_width <= 600 && tile_height <= 800);
                assert!(x >= left && x < left + tile_width);
                assert!(y >= top && y < top + tile_height);
            }
        }
    }

    #[test]
    fn finds_certain_words_and_ignores_blank_paper_and_faint_speckles() {
        // These models score blank paper just over 0.2.
        let mut scores = NdTensor::zeros([100, 200]);
        scores.apply(|_| 0.21);
        let mut mark = |left: usize, top: usize, score: f32| {
            for y in top..top + 12 {
                for x in left..left + 40 {
                    scores[[y, x]] = score;
                }
            }
        };
        mark(10, 10, 0.99);
        mark(100, 60, 0.75);
        let words = words_in(&scores);
        assert_eq!(words.len(), 1);
        let center = words[0].center();
        assert!((center.x - 30.).abs() < 2. && (center.y - 16.).abs() < 2.);
    }
}
