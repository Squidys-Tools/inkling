//! When two pictures are near-identical: a re-encoded or resized copy, but not
//! an edited or recoloured one.
//!
//! A picture's fingerprint is the mean grey of each cell of a fine grid, with the
//! mean colour of each cell of a coarse grid beside it. A 64-bit hash cannot tell
//! two screenshots of one window apart, so near-identical means every cell is
//! within [`TOLERANCE`]: a re-encode or a resize to half stays under it, a word
//! added to a 1440p screenshot does not.

use image::DynamicImage;

use crate::{decode_image_checked, oriented_dimensions};

const EDGE: usize = 64;
const COARSE_EDGE: usize = 8;
const TOLERANCE: u8 = 12;
/// Larger pictures match by their bytes only; decoding them would hold up the save.
const MOST_PIXELS: u64 = 25_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageFingerprint {
    pub grid: Vec<u8>,
    pub coarse: Vec<u8>,
}

fn all_within(left: &[u8], right: &[u8], most: u8) -> bool {
    left.len() == right.len() && left.iter().zip(right).all(|(a, b)| a.abs_diff(*b) <= most)
}

/// Compared first: it rules out most pictures, and keeps apart a recoloured or
/// greyscale copy, which the fine grid alone would match.
#[must_use]
pub fn coarsely_alike(left: &[u8], right: &[u8]) -> bool {
    all_within(left, right, TOLERANCE + 1)
}

/// Whether two fine grids are the same picture.
#[must_use]
pub fn grids_alike(left: &[u8], right: &[u8]) -> bool {
    all_within(left, right, TOLERANCE)
}

/// Reads a picture's fingerprint. `None` for what is matched by its bytes only:
/// pictures that cannot be decoded, very large ones, and GIFs, whose first frame
/// says nothing about the rest.
#[must_use]
pub fn fingerprint(bytes: &[u8]) -> Option<ImageFingerprint> {
    if bytes.starts_with(b"GIF8") {
        return None;
    }
    let (width, height) = oriented_dimensions(bytes).ok()?;
    if u64::from(width) * u64::from(height) > MOST_PIXELS {
        return None;
    }
    Some(of_image(&decode_image_checked(bytes).ok()?))
}

/// See-through parts are laid over mid grey, so that two shapes of one colour
/// stay two pictures.
fn flattened(image: &DynamicImage) -> Vec<u8> {
    if !image.color().has_alpha() {
        return image.to_rgb8().into_raw();
    }
    let rgba = image.to_rgba8();
    let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
    for pixel in rgba.pixels() {
        let [r, g, b, a] = pixel.0.map(u32::from);
        for channel in [r, g, b] {
            let over = (channel * a + 128 * (255 - a) + 127) / 255;
            rgb.push(u8::try_from(over).unwrap_or(u8::MAX));
        }
    }
    rgb
}

/// Which cells each source column or row covers, and by how many of its pixels.
fn spans(length: usize) -> Vec<Vec<(usize, f64)>> {
    #[allow(clippy::cast_precision_loss)]
    let scale = EDGE as f64 / length as f64;
    (0..length)
        .map(|index| {
            #[allow(clippy::cast_precision_loss)]
            let start = index as f64 * scale;
            let end = start + scale;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let mut cell = start.floor() as usize;
            let mut covered = Vec::new();
            #[allow(clippy::cast_precision_loss)]
            while (cell as f64) < end && cell < EDGE {
                let part = end.min(cell as f64 + 1.0) - start.max(cell as f64);
                covered.push((cell, part / scale));
                cell += 1;
            }
            covered
        })
        .collect()
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn of_image(image: &DynamicImage) -> ImageFingerprint {
    let width = image.width() as usize;
    let height = image.height() as usize;
    let pixels = flattened(image);
    let columns = spans(width);
    let rows = spans(height);
    // Exact means, not a resampling filter: filters differ by scale and overshoot
    // at sharp edges, so a picture and its resized copy would disagree.
    let area = (width as f64 / EDGE as f64) * (height as f64 / EDGE as f64);
    let mut means = vec![[0.0_f64; 3]; EDGE * EDGE];
    let mut row = [[0.0_f64; 3]; EDGE];
    for (line, covered) in pixels.chunks_exact(width * 3).zip(&rows) {
        row.fill([0.0; 3]);
        for (pixel, cells) in line.as_chunks::<3>().0.iter().zip(&columns) {
            for &(cell, weight) in cells {
                for (sum, &value) in row[cell].iter_mut().zip(pixel) {
                    *sum += f64::from(value) * weight;
                }
            }
        }
        for &(down, weight) in covered {
            for (mean, sum) in means[down * EDGE..(down + 1) * EDGE].iter_mut().zip(&row) {
                for (mean, sum) in mean.iter_mut().zip(sum) {
                    *mean += sum * weight / area;
                }
            }
        }
    }
    let grid = means
        .iter()
        .map(|[r, g, b]| (0.299 * r + 0.587 * g + 0.114 * b).round() as u8)
        .collect();
    let block = EDGE / COARSE_EDGE;
    let mut sums = vec![[0.0_f64; 3]; COARSE_EDGE * COARSE_EDGE];
    for (at, mean) in means.iter().enumerate() {
        let coarse = (at / EDGE / block) * COARSE_EDGE + (at % EDGE) / block;
        for (sum, value) in sums[coarse].iter_mut().zip(mean) {
            *sum += value;
        }
    }
    let coarse = sums
        .iter()
        .flatten()
        .map(|sum| (sum / (block * block) as f64).round() as u8)
        .collect();
    ImageFingerprint { grid, coarse }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgb, RgbImage, Rgba, RgbaImage, imageops};

    fn encoded(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image.write_to(&mut bytes, format).expect("encode");
        bytes.into_inner()
    }

    /// Blocks of different colours, as a stand-in for a photograph.
    #[allow(clippy::cast_possible_truncation)]
    fn picture() -> RgbImage {
        RgbImage::from_fn(640, 480, |x, y| {
            Rgb([
                (x / 3) as u8,
                (y / 2) as u8,
                if (x / 80 + y / 60) % 2 == 0 { 40 } else { 200 },
            ])
        })
    }

    fn same(left: &ImageFingerprint, right: &ImageFingerprint) -> bool {
        coarsely_alike(&left.coarse, &right.coarse) && grids_alike(&left.grid, &right.grid)
    }

    #[test]
    fn matches_copies_and_not_edits() {
        let original = DynamicImage::ImageRgb8(picture());
        let first = fingerprint(&encoded(&original, ImageFormat::Png)).expect("png");
        let reencoded = fingerprint(&encoded(&original, ImageFormat::Jpeg)).expect("jpeg");
        assert!(same(&first, &reencoded));
        let half = original.resize_exact(320, 240, imageops::FilterType::Triangle);
        let half = fingerprint(&encoded(&half, ImageFormat::Png)).expect("half");
        assert!(same(&first, &half));

        let mut marked = picture();
        for x in 100..180 {
            for y in 200..220 {
                marked.put_pixel(x, y, Rgb([255, 255, 255]));
            }
        }
        let marked = DynamicImage::ImageRgb8(marked);
        let marked = fingerprint(&encoded(&marked, ImageFormat::Png)).expect("marked");
        assert!(!same(&first, &marked));
        let grey = DynamicImage::ImageLuma8(original.to_luma8());
        let grey = fingerprint(&encoded(&grey, ImageFormat::Png)).expect("grey");
        assert!(!same(&first, &grey));
    }

    #[test]
    fn see_through_shapes_of_one_colour_stay_apart() {
        let shape = |left: bool| {
            let image = RgbaImage::from_fn(64, 64, |x, _| {
                Rgba([0, 0, 0, if (x < 32) == left { 255 } else { 0 }])
            });
            fingerprint(&encoded(&DynamicImage::ImageRgba8(image), ImageFormat::Png)).expect("png")
        };
        assert!(!same(&shape(true), &shape(false)));
    }
}
