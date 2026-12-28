//! Optical character recognition that runs on this computer.
//!
//! [`PaddleEngine`] runs `PaddleOCR`'s PP-OCRv5 mobile models (Latin script) on
//! ONNX Runtime: one finds the lines of text, the other reads each line. They are
//! pinned by revision and SHA-256 and downloaded once into the library's
//! `models/` directory. Nothing here touches the network except
//! [`OcrEngine::prepare`].

mod models;

use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, Rgb, RgbImage, RgbaImage};
use ort::value::Tensor;
use rten_imageproc::{
    PointF, RetrievalMode, RotatedRect, Vec2, find_contours, min_area_rect, simplify_polygon,
};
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

/// The `PaddleOCR` models, loaded on first use.
pub struct PaddleEngine {
    directory: PathBuf,
    loaded: Mutex<Option<models::Models>>,
}

impl std::fmt::Debug for PaddleEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PaddleEngine")
            .field("directory", &self.directory)
            .finish_non_exhaustive()
    }
}

impl PaddleEngine {
    /// `models_directory` is the library's `models/` directory. Creating this reads nothing.
    #[must_use]
    pub fn new(models_directory: &Path) -> Self {
        Self {
            directory: models_directory.join(models::DIRECTORY),
            loaded: Mutex::new(None),
        }
    }
}

impl OcrEngine for PaddleEngine {
    fn prepare(&self) -> PrepareFuture<'_> {
        Box::pin(models::fetch(&self.directory))
    }

    fn recognize(&self, image_bytes: &[u8]) -> Result<String, OcrError> {
        let image = decode_for_ocr(image_bytes)?;
        // A panic mid-read leaves sessions that can still be used.
        let mut loaded = self.loaded.lock().unwrap_or_else(PoisonError::into_inner);
        if loaded.is_none() {
            *loaded = Some(models::load(&self.directory)?);
        }
        let Some(models) = loaded.as_mut() else {
            return Err(OcrError::Unavailable("not loaded".to_owned()));
        };
        read(models, &image)
    }
}

fn failed(error: impl std::fmt::Display) -> OcrError {
    OcrError::Failed(error.to_string())
}

/// The finder misses small text, so a small picture is enlarged until its short
/// edge is this long, but no more than [`MOST_ENLARGED`] times.
const FINDER_SHORT_EDGE: u32 = 736;
const MOST_ENLARGED: f32 = 4.0;
/// Enlarging stops here, to bound the time one picture takes.
const MOST_SEARCHED_PIXELS: f32 = 16_000_000.0;

/// A large picture is searched a tile at a time, to bound the memory the finder
/// takes. Each pixel is judged by the one tile whose core holds it, and the
/// margin gives that tile the pixel's surroundings.
const CORE: u32 = 960;
const MARGIN: u32 = 160;
/// The finder takes sides that are multiples of this.
const FINDER_STEP: u32 = 32;

/// How likely to be text a pixel must be to belong to a line, how likely the
/// line's pixels must be on average, and how far past them the letters reach.
const LINE_PIXEL: f32 = 0.3;
const LINE_SCORE: f32 = 0.5;
const UNCLIP: f32 = 1.6;

/// The reader takes a line this tall, padded to at least this wide.
const LINE_HEIGHT: u32 = 48;
const NARROWEST_LINE: u32 = 320;
const WIDEST_LINE: u32 = 4_800;
/// A line the reader is less sure of than this is noise.
const SURE_LINE: f32 = 0.5;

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
    for down in cores(height, CORE) {
        for across in cores(width, CORE) {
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

/// A picture as the models take it: blue, green and red planes from -1 to 1,
/// with the space past the picture left at zero.
#[allow(clippy::cast_possible_truncation)]
fn tensor(image: &RgbImage, width: u32, height: u32) -> Result<Tensor<f32>, OcrError> {
    let (wide, tall) = (width as usize, height as usize);
    let mut values = vec![0.0_f32; 3 * wide * tall];
    for (x, y, pixel) in image.enumerate_pixels() {
        let at = y as usize * wide + x as usize;
        for (plane, channel) in [2, 1, 0].into_iter().enumerate() {
            values[plane * wide * tall + at] = f32::from(pixel.0[channel]) / 127.5 - 1.0;
        }
    }
    Tensor::from_array(([1_i64, 3, i64::from(height), i64::from(width)], values)).map_err(failed)
}

/// How much to enlarge a picture before searching it.
#[allow(clippy::cast_precision_loss)]
fn finder_scale(width: u32, height: u32) -> f32 {
    let wanted = FINDER_SHORT_EDGE as f32 / width.min(height) as f32;
    let room = (MOST_SEARCHED_PIXELS / (width as f32 * height as f32)).sqrt();
    wanted.min(MOST_ENLARGED).min(room).max(1.0)
}

/// How likely each pixel of `image` is to be text, row by row.
fn scores(models: &mut models::Models, image: &RgbImage) -> Result<Vec<f32>, OcrError> {
    let (width, height) = image.dimensions();
    let mut scores = vec![0.0_f32; width as usize * height as usize];
    for tile in tiles(width, height) {
        let (left, top, tile_width, tile_height) = tile.search;
        let part = imageops::crop_imm(image, left, top, tile_width, tile_height).to_image();
        let padded_width = tile_width.next_multiple_of(FINDER_STEP);
        let padded_height = tile_height.next_multiple_of(FINDER_STEP);
        let input = tensor(&part, padded_width, padded_height)?;
        let outputs = models.finder.run(ort::inputs![input]).map_err(failed)?;
        let (_, found) = outputs[0].try_extract_tensor::<f32>().map_err(failed)?;
        if found.len() != padded_width as usize * padded_height as usize {
            return Err(failed("the finder answered with the wrong size"));
        }
        for y in tile.down.0..tile.down.1 {
            let from = (y - top) as usize * padded_width as usize + (tile.across.0 - left) as usize;
            let to = y as usize * width as usize + tile.across.0 as usize;
            let length = (tile.across.1 - tile.across.0) as usize;
            scores[to..to + length].copy_from_slice(&found[from..from + length]);
        }
    }
    Ok(scores)
}

/// The lines marked on a map of how likely each pixel is to be text.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn lines_in(scores: &[f32], width: usize, height: usize) -> Vec<RotatedRect> {
    let mut mask = NdTensor::<bool, 2>::zeros([height, width]);
    for y in 0..height {
        for x in 0..width {
            // One pixel of growth joins letters that are a hair apart.
            mask[[y, x]] = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().any(|&(dx, dy)| {
                x >= dx && y >= dy && scores[(y - dy) * width + (x - dx)] > LINE_PIXEL
            });
        }
    }
    find_contours(mask.view(), RetrievalMode::External)
        .iter()
        .filter_map(|outline| {
            let points: Vec<_> = outline.iter().map(|p| p.to_f32()).collect();
            let line = min_area_rect(&simplify_polygon(&points, 1.))?;
            if line.width().min(line.height()) < 3. {
                return None;
            }
            let across = outline.iter().map(|p| p.x as usize);
            let down = outline.iter().map(|p| p.y as usize);
            let (left, right) = (across.clone().min()?, across.max()?);
            let (top, bottom) = (down.clone().min()?, down.max()?);
            let (mut total, mut count) = (0.0_f32, 0_u32);
            for y in top..=bottom {
                for x in left..=right {
                    if line.contains(PointF::from_yx(y as f32, x as f32)) {
                        total += scores[y * width + x];
                        count += 1;
                    }
                }
            }
            if count == 0 || total / (count as f32) < LINE_SCORE {
                return None;
            }
            // The model marks the middle of each line, not the whole of its letters.
            let around = 2. * (line.width() + line.height());
            let reach = line.width() * line.height() * UNCLIP / around;
            Some(line.expanded(2. * reach, 2. * reach))
        })
        .collect()
}

/// Where a line sits in the picture, along the way it is read.
#[derive(Debug, Clone, Copy)]
struct Line {
    center: PointF,
    /// Unit vector from the start of the line to its end.
    along: Vec2,
    length: f32,
    height: f32,
}

impl Line {
    /// Of a box's two directions, text runs along the flatter one, left to
    /// right. A box much taller than it is wide holds text turned on its side.
    fn of(rect: &RotatedRect) -> Self {
        let up = rect.up_axis();
        let side = up.perpendicular();
        let (mut along, mut length, mut height) = if side.x.abs() >= up.x.abs() {
            (side, rect.width(), rect.height())
        } else {
            (up, rect.height(), rect.width())
        };
        if along.x < 0. {
            along = along * -1.;
        }
        if height >= 1.5 * length {
            along = Vec2::from_xy(-along.y, along.x);
            if along.y < 0. {
                along = along * -1.;
            }
            std::mem::swap(&mut length, &mut height);
        }
        Self {
            center: rect.center(),
            along,
            length,
            height,
        }
    }

    /// The line cut out of the picture and laid flat, as tall as the reader takes.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    fn cut_from(&self, image: &RgbImage, scale: f32) -> RgbImage {
        let wanted = (LINE_HEIGHT as f32 * self.length / self.height).ceil();
        let width = (wanted as u32).clamp(1, WIDEST_LINE);
        let down = Vec2::from_xy(-self.along.y, self.along.x);
        let last = (image.width() - 1, image.height() - 1);
        RgbImage::from_fn(width, LINE_HEIGHT, |x, y| {
            let a = ((x as f32 + 0.5) / width as f32 - 0.5) * self.length;
            let d = ((y as f32 + 0.5) / LINE_HEIGHT as f32 - 0.5) * self.height;
            // Lines are found on the enlarged picture and cut from the original.
            let at_x = (self.center.x + self.along.x * a + down.x * d) / scale - 0.5;
            let at_y = (self.center.y + self.along.y * a + down.y * d) / scale - 0.5;
            between(
                image,
                at_x.clamp(0., last.0 as f32),
                at_y.clamp(0., last.1 as f32),
            )
        })
    }
}

/// The color at a point between pixels.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn between(image: &RgbImage, x: f32, y: f32) -> Rgb<u8> {
    let (left, top) = (x as u32, y as u32);
    let right = (left + 1).min(image.width() - 1);
    let bottom = (top + 1).min(image.height() - 1);
    let (fx, fy) = (x - left as f32, y - top as f32);
    Rgb(std::array::from_fn(|channel| {
        let at = |x, y| f32::from(image.get_pixel(x, y).0[channel]);
        let upper = at(left, top) * (1. - fx) + at(right, top) * fx;
        let lower = at(left, bottom) * (1. - fx) + at(right, bottom) * fx;
        (upper * (1. - fy) + lower * fy).round() as u8
    }))
}

/// Turns the reader's guess at each step into text, with how sure it was of it.
/// Class 0 is "nothing new", a repeat is the same letter seen twice, and the
/// class after the alphabet is a space.
#[allow(clippy::cast_precision_loss)]
fn spell(steps: &[f32], alphabet: &[&str]) -> (String, f32) {
    let classes = alphabet.len() + 2;
    let mut text = String::new();
    let (mut total, mut count, mut last) = (0.0_f32, 0_u32, 0);
    for step in steps.chunks_exact(classes) {
        let (class, sureness) = step
            .iter()
            .copied()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or_default();
        if class != 0 && class != last {
            text.push_str(alphabet.get(class - 1).copied().unwrap_or(" "));
            total += sureness;
            count += 1;
        }
        last = class;
    }
    (text, total / count.max(1) as f32)
}

/// Joins lines top to bottom, putting those level with each other on one row.
fn in_reading_order(mut lines: Vec<(Line, String)>) -> String {
    lines.sort_by(|a, b| a.0.center.y.total_cmp(&b.0.center.y));
    let mut rows: Vec<Vec<(Line, String)>> = Vec::new();
    for (line, text) in lines {
        match rows.last_mut() {
            Some(row)
                if (line.center.y - row[0].0.center.y).abs()
                    < 0.5 * line.height.min(row[0].0.height) =>
            {
                row.push((line, text));
            }
            _ => rows.push(vec![(line, text)]),
        }
    }
    let mut all = String::new();
    for mut row in rows {
        row.sort_by(|a, b| a.0.center.x.total_cmp(&b.0.center.x));
        let row: Vec<_> = row.into_iter().map(|(_, text)| text).collect();
        let row = row.join(" ");
        if all.len() + row.len() + 1 > MAX_OCR_TEXT_BYTES {
            break;
        }
        if !all.is_empty() {
            all.push('\n');
        }
        all.push_str(&row);
    }
    all
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn read(models: &mut models::Models, image: &RgbImage) -> Result<String, OcrError> {
    let (width, height) = image.dimensions();
    let scale = finder_scale(width, height);
    let enlarged = (scale > 1.0).then(|| {
        let size = |side: u32| (side as f32 * scale).round() as u32;
        imageops::resize(image, size(width), size(height), FilterType::Triangle)
    });
    let searched = enlarged.as_ref().unwrap_or(image);
    let found = scores(models, searched)?;
    let boxes = lines_in(
        &found,
        searched.width() as usize,
        searched.height() as usize,
    );

    let alphabet = models::alphabet();
    let mut lines = Vec::new();
    for line in boxes.iter().map(Line::of) {
        let cut = line.cut_from(image, scale);
        let input = tensor(&cut, cut.width().max(NARROWEST_LINE), LINE_HEIGHT)?;
        let outputs = models.reader.run(ort::inputs![input]).map_err(failed)?;
        let (shape, steps) = outputs[0].try_extract_tensor::<f32>().map_err(failed)?;
        if shape.last() != i64::try_from(alphabet.len() + 2).ok().as_ref() {
            return Err(failed("the reader does not match its alphabet"));
        }
        let (text, sureness) = spell(steps, &alphabet);
        let text = text.trim();
        if sureness >= SURE_LINE && !text.is_empty() {
            lines.push((line, text.to_owned()));
        }
    }
    Ok(in_reading_order(lines))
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
    fn decodes_to_colour_with_clear_areas_filled_white() {
        let mut image = ImageBuffer::from_pixel(8, 4, Rgba([0_u8, 0, 0, 0]));
        image.put_pixel(1, 1, Rgba([0, 0, 0, 255]));
        image.put_pixel(2, 2, Rgba([200, 40, 0, 255]));
        let flat = decode_for_ocr(&png(&DynamicImage::ImageRgba8(image))).expect("decode");
        assert_eq!(flat.dimensions(), (8, 4));
        assert_eq!(flat.get_pixel(0, 0).0, [255, 255, 255]);
        assert_eq!(flat.get_pixel(1, 1).0, [0, 0, 0]);
        assert_eq!(flat.get_pixel(2, 2).0, [200, 40, 0]);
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
                assert!(tile_width <= CORE + 2 * MARGIN && tile_height <= CORE + 2 * MARGIN);
                assert!(x >= left && x < left + tile_width);
                assert!(y >= top && y < top + tile_height);
            }
        }
    }

    #[test]
    fn enlarges_small_pictures_for_the_finder_within_bounds() {
        assert!((finder_scale(1_920, 1_080) - 1.0).abs() < f32::EPSILON);
        assert!((finder_scale(1_000, 368) - 2.0).abs() < 0.001);
        // A thin strip stops at the largest enlargement.
        assert!((finder_scale(900, 40) - MOST_ENLARGED).abs() < f32::EPSILON);
        // A long narrow page is not enlarged past the pixel budget.
        let scale = finder_scale(400, 16_000);
        assert!(scale * scale * 400.0 * 16_000.0 <= MOST_SEARCHED_PIXELS * 1.001);
    }

    #[test]
    fn finds_sure_lines_and_ignores_blank_paper_and_faint_speckles() {
        let (width, height) = (200, 100);
        let mut scores = vec![0.21_f32; width * height];
        let mut mark = |left: usize, top: usize, score: f32| {
            for y in top..top + 12 {
                for x in left..left + 40 {
                    scores[y * width + x] = score;
                }
            }
        };
        mark(10, 10, 0.99);
        mark(100, 60, 0.4);
        let lines = lines_in(&scores, width, height);
        assert_eq!(lines.len(), 1);
        let line = Line::of(&lines[0]);
        assert!((line.center.x - 30.).abs() < 2. && (line.center.y - 16.).abs() < 2.);
        // Read left to right, and grown to take in the whole of the letters.
        assert!(line.along.x > 0.99);
        assert!(line.length > 50. && line.height > 25. && line.height < line.length);
    }

    #[test]
    fn a_box_on_its_side_is_read_downwards() {
        let upright = RotatedRect::new(PointF::from_yx(50., 10.), Vec2::from_xy(0., -1.), 12., 80.);
        let line = Line::of(&upright);
        assert!(line.along.y > 0.99);
        assert!((line.length - 80.).abs() < 0.01 && (line.height - 12.).abs() < 0.01);
    }

    #[test]
    fn spells_repeats_once_and_knows_how_sure_it_was() {
        // Classes: nothing, "a", "é", space.
        let step = |class: usize, sureness: f32| {
            let mut step = [0.0_f32; 4];
            step[class] = sureness;
            step
        };
        let steps = [
            step(1, 0.9),
            step(1, 0.9),
            step(0, 1.0),
            step(1, 0.7),
            step(3, 0.8),
            step(2, 0.6),
        ]
        .concat();
        let (text, sureness) = spell(&steps, &["a", "é"]);
        assert_eq!(text, "aa é");
        assert!((sureness - 0.75).abs() < 0.001);
    }

    #[test]
    fn rows_read_left_to_right_and_top_to_bottom() {
        let line = |x: f32, y: f32| Line {
            center: PointF::from_yx(y, x),
            along: Vec2::from_xy(1., 0.),
            length: 40.,
            height: 20.,
        };
        let text = in_reading_order(vec![
            (line(20., 60.), "second".to_owned()),
            (line(200., 12.), "right".to_owned()),
            (line(20., 16.), "left".to_owned()),
        ]);
        assert_eq!(text, "left right\nsecond");
    }
}
