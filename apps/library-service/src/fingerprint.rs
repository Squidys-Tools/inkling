//! What capture reads from an image before it saves it: its size, from the header, and a
//! fingerprint that finds the same picture saved before in another size or format. Follows
//! `inspectImage` and `imageFingerprint` in `packages/jobs/src/thumbnail.ts`, and
//! `packages/ingestion/src/image-fingerprint.ts`. It runs here so that a worker that is busy,
//! or starting again, never delays a save.

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbaImage};
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
use std::io::Cursor;

const EDGE: usize = 64;
const COARSE_EDGE: usize = 8;
const TOLERANCE: u8 = 12;
/// What a screen or a phone camera makes. A larger image matches by its bytes alone.
const MOST_PIXELS: u64 = 25_000_000;

/// The bytes are no image.
#[derive(Debug)]
pub struct NotAnImage;

pub fn decoder(bytes: &[u8]) -> Option<impl ImageDecoder + '_> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    // Only the header is read until something asks for the pixels.
    reader.limits(Limits::no_limits());
    reader.into_decoder().ok()
}

pub fn is_turned(orientation: Orientation) -> bool {
    use Orientation::{Rotate270, Rotate270FlipH, Rotate90, Rotate90FlipH};
    matches!(
        orientation,
        Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH
    )
}

fn number<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
    bytes.get(at..)?.first_chunk().copied()
}

/// Whether an icon's directory points at pictures inside the file.
fn is_icon(bytes: &[u8]) -> bool {
    let entries = || {
        let count = usize::from(u16::from_le_bytes(number(bytes, 4)?));
        let end = 6 + count * 16;
        let whole = (0..count).all(|index| {
            let word = |at| Some(u32::from_le_bytes(number(bytes, 6 + index * 16 + at)?) as usize);
            let (Some(size), Some(offset)) = (word(8), word(12)) else {
                return false;
            };
            size >= 12 && offset >= end && offset + size <= bytes.len()
        });
        Some(count > 0 && end <= bytes.len() && whole)
    };
    entries().unwrap_or(false)
}

/// The size an AVIF or HEIC says it has: that of its largest part, turned as it asks to be.
fn boxed_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.get(4..8)? != b"ftyp" {
        return None;
    }
    let head = &bytes[..bytes.len().min(64 * 1024)];
    let after = |name: &'static [u8]| {
        head.windows(4)
            .enumerate()
            .filter(move |(_, window)| *window == name)
            .map(|(at, _)| at + 4)
    };
    let (width, height) = after(b"ispe")
        .filter_map(|at| {
            let side = |at| Some(u32::from_be_bytes(number(head, at)?));
            Some((side(at + 4)?, side(at + 8)?))
        })
        .max_by_key(|(width, height)| u64::from(*width) * u64::from(*height))?;
    let turned = after(b"irot").any(|at| head.get(at).is_some_and(|angle| angle & 1 == 1));
    Some(if turned {
        (height, width)
    } else {
        (width, height)
    })
}

/// The size an image shows at, or `None` when only its thumbnail will tell. It refuses what is
/// not an image, never what is large or damaged.
pub fn size(bytes: &[u8]) -> Result<Option<(u32, u32)>, NotAnImage> {
    if let Some(size) = boxed_size(bytes) {
        return Ok(Some(size));
    }
    match image::guess_format(bytes) {
        Ok(ImageFormat::Ico) => is_icon(bytes).then_some(None).ok_or(NotAnImage),
        Ok(ImageFormat::Bmp) => Ok(None),
        Ok(
            ImageFormat::Jpeg
            | ImageFormat::Png
            | ImageFormat::Gif
            | ImageFormat::WebP
            | ImageFormat::Tiff,
        ) => Ok(decoder(bytes).map(|mut decoder| {
            let (width, height) = decoder.dimensions();
            match decoder.orientation() {
                Ok(orientation) if is_turned(orientation) => (height, width),
                _ => (width, height),
            }
        })),
        _ => {
            let head = bytes[..bytes.len().min(1000)].to_ascii_lowercase();
            let is_svg = head.windows(4).any(|window| window == b"<svg");
            is_svg.then_some(None).ok_or(NotAnImage)
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Fingerprint {
    /// The mean color of each cell of a coarse grid. Rules out most images on its own.
    pub coarse: Vec<u8>,
    /// The mean gray of each cell of a fine one.
    pub fine: Vec<u8>,
}

/// Which cells each source column or row covers, and by how much.
fn spans(length: usize) -> Vec<Vec<(usize, f64)>> {
    let scale = EDGE as f64 / length as f64;
    (0..length)
        .map(|index| {
            let start = index as f64 * scale;
            let end = start + scale;
            (start as usize..EDGE)
                .take_while(|cell| (*cell as f64) < end)
                .map(|cell| {
                    let covered = end.min((cell + 1) as f64) - start.max(cell as f64);
                    (cell, covered / scale)
                })
                .collect()
        })
        .collect()
}

/// Exact means and not a resampling filter: filters differ by scale, so an image and its
/// resized copy would disagree.
fn cell_means(pixels: &[u8], width: usize, height: usize) -> Vec<[f64; 3]> {
    let columns = spans(width);
    let area = (width as f64 / EDGE as f64) * (height as f64 / EDGE as f64);
    let mut means = vec![[0.0; 3]; EDGE * EDGE];
    for (line, covered) in pixels.chunks_exact(width * 3).zip(spans(height)) {
        let mut row = [[0.0; 3]; EDGE];
        for (pixel, cells) in line.as_chunks::<3>().0.iter().zip(&columns) {
            for (cell, weight) in cells {
                for band in 0..3 {
                    row[*cell][band] += f64::from(pixel[band]) * weight;
                }
            }
        }
        for (cell, weight) in covered {
            for (mean, sum) in means[cell * EDGE..].iter_mut().zip(&row) {
                for band in 0..3 {
                    mean[band] += sum[band] * (weight / area);
                }
            }
        }
    }
    means
}

fn rounded(value: f64) -> u8 {
    (value + 0.5).floor() as u8
}

fn of_pixels(pixels: &[u8], width: usize, height: usize) -> Fingerprint {
    let means = cell_means(pixels, width, height);
    let block = EDGE / COARSE_EDGE;
    let mut sums = vec![0.0; COARSE_EDGE * COARSE_EDGE * 3];
    for (cell, mean) in means.iter().enumerate() {
        let coarse = (cell / EDGE / block) * COARSE_EDGE + cell % EDGE / block;
        for band in 0..3 {
            sums[coarse * 3 + band] += mean[band];
        }
    }
    Fingerprint {
        coarse: sums
            .into_iter()
            .map(|sum| rounded(sum / (block * block) as f64))
            .collect(),
        fine: means
            .iter()
            .map(|[red, green, blue]| rounded(0.299 * red + 0.587 * green + 0.114 * blue))
            .collect(),
    }
}

/// The picture in the colors a screen shows, or `None` for a profile this cannot read, as of a
/// picture meant for print.
pub fn in_srgb(picture: RgbaImage, profile: Option<Vec<u8>>) -> Option<RgbaImage> {
    let Some(profile) = profile.and_then(|icc| ColorProfile::new_from_slice(&icc).ok()) else {
        return Some(picture);
    };
    match profile.color_space {
        DataColorSpace::Rgb => {
            let shown = profile
                .create_transform_8bit(
                    Layout::Rgba,
                    &ColorProfile::new_srgb(),
                    Layout::Rgba,
                    TransformOptions::default(),
                )
                .ok()?;
            let mut converted = vec![0; picture.as_raw().len()];
            shown.transform(picture.as_raw(), &mut converted).ok()?;
            RgbaImage::from_raw(picture.width(), picture.height(), converted)
        }
        DataColorSpace::Gray => Some(picture),
        _ => None,
    }
}

/// The picture's fingerprint as a screen shows it: upright, in sRGB, on white. `None` when it
/// cannot be read here, and then only its bytes can match.
pub fn fingerprint(bytes: &[u8]) -> Option<Fingerprint> {
    // The other service reads neither, and a library may go back to it.
    if let Ok(ImageFormat::Bmp | ImageFormat::Ico) = image::guess_format(bytes) {
        return None;
    }
    let mut decoder = decoder(bytes)?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MOST_PIXELS || width == 0 || height == 0 {
        return None;
    }
    let orientation = decoder.orientation().ok()?;
    let profile = decoder.icc_profile().ok().flatten();
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(orientation);
    let picture = in_srgb(picture.into_rgba8(), profile)?;
    let on_white: Vec<u8> = picture
        .pixels()
        .flat_map(|pixel| {
            let [red, green, blue, alpha] = pixel.0.map(u32::from);
            [red, green, blue].map(|band| ((band * alpha + 255 * (255 - alpha)) / 255) as u8)
        })
        .collect();
    Some(of_pixels(
        &on_white,
        picture.width() as usize,
        picture.height() as usize,
    ))
}

fn within(left: &[u8], right: &[u8], tolerance: u8) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| left.abs_diff(*right) <= tolerance)
}

pub fn coarsely_alike(left: &[u8], right: &[u8]) -> bool {
    within(left, right, TOLERANCE + 1)
}

pub fn finely_alike(left: &[u8], right: &[u8]) -> bool {
    within(left, right, TOLERANCE)
}
