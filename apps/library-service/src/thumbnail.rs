//! The small picture a card shows, and the colors search knows an image by, as
//! `packages/jobs/src/thumbnail.ts` makes them. Both give `None` for a picture they cannot
//! read, which the worker then tries: AVIF, HEIC, SVG, pictures for print and huge ones.

use crate::colors::{family_of_pixel, FAMILIES};
use crate::fingerprint::{decoder, in_srgb, is_turned};
use fast_image_resize::{FilterType, IntoImageView, ResizeAlg, ResizeOptions, Resizer};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, RgbImage, Rgba, RgbaImage};
use serde_json::{json, Value};
use std::collections::HashMap;
use webp::{Encoder, WebPConfig};

const EDGE: u32 = 512;
const PALETTE_EDGE: u32 = 64;
/// It is read whole, at up to four bytes a pixel.
const MOST_PIXELS: u64 = 50_000_000;

pub struct Thumbnail {
    pub bytes: Vec<u8>,
    /// The size the whole picture shows at.
    pub width: u32,
    pub height: u32,
}

/// A picture made no larger than an edge, and what is still to be done to stand it upright.
struct Reduced {
    picture: RgbaImage,
    is_opaque: bool,
    orientation: Orientation,
    /// Of the whole picture, as it is stored.
    size: (u32, u32),
}

/// Whether a JPEG holds four inks. The decoder makes RGB of them without saying so, in colors far
/// from the printed ones.
fn is_for_print(bytes: &[u8]) -> bool {
    let mut left = match bytes {
        [0xff, 0xd8, left @ ..] => left,
        _ => return false,
    };
    while let [0xff, marker, after @ ..] = left {
        match marker {
            // Filler before a marker.
            0xff => left = &left[1..],
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                return after.get(7) == Some(&4);
            }
            0xda => return false,
            _ => {
                let [high, low, ..] = after else {
                    return false;
                };
                let length = usize::from(u16::from_be_bytes([*high, *low]));
                left = after.get(length..).unwrap_or_default();
            }
        }
    }
    false
}

/// A picture as it is stored, how it is turned, and what its colors mean.
type Whole = (DynamicImage, Orientation, Option<Vec<u8>>);

fn whole(bytes: &[u8]) -> Option<Whole> {
    if is_for_print(bytes) {
        return None;
    }
    let mut decoder = decoder(bytes)?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MOST_PIXELS {
        return None;
    }
    let orientation = decoder.orientation().ok()?;
    let profile = decoder.icc_profile().ok().flatten();
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    if picture.pixel_type().is_none() {
        picture = picture.into_rgba8().into();
    }
    Some((picture, orientation, profile))
}

/// A whole picture as it is meant to be seen, on white where it is clear.
pub fn upright(bytes: &[u8]) -> Option<RgbImage> {
    let (picture, orientation, profile) = whole(bytes)?;
    let has_alpha = picture.color().has_alpha();
    let mut picture = in_srgb(picture.into_rgba8(), profile)?;
    if has_alpha {
        for Rgba([color @ .., alpha]) in picture.pixels_mut() {
            for part in color {
                let mixed = u32::from(*part) * u32::from(*alpha) + 255 * u32::from(255 - *alpha);
                *part = (mixed / 255) as u8;
            }
        }
    }
    let mut upright = DynamicImage::from(DynamicImage::from(picture).into_rgb8());
    upright.apply_orientation(orientation);
    Some(upright.into_rgb8())
}

/// The middle of a picture as an upright square, as the image model sees it.
pub fn square(bytes: &[u8], edge: u32) -> Option<RgbaImage> {
    let (picture, orientation, profile) = whole(bytes)?;
    let mut small = DynamicImage::new(edge, edge, picture.color());
    let options = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(FilterType::CatmullRom))
        .fit_into_destination(Some((0.5, 0.5)));
    Resizer::new().resize(&picture, &mut small, &options).ok()?;
    let mut upright = DynamicImage::from(in_srgb(small.into_rgba8(), profile)?);
    upright.apply_orientation(orientation);
    Some(upright.into_rgba8())
}

fn reduced(bytes: &[u8], edge: u32) -> Option<Reduced> {
    let (mut picture, orientation, profile) = whole(bytes)?;
    let size @ (width, height) = (picture.width(), picture.height());
    let is_opaque = !picture.color().has_alpha();
    let scale = f64::from(edge) / f64::from(width.max(height));
    if scale < 1.0 {
        let side = |length| ((f64::from(length) * scale).round() as u32).max(1);
        let mut small = DynamicImage::new(side(width), side(height), picture.color());
        Resizer::new().resize(&picture, &mut small, None).ok()?;
        picture = small;
    }
    Some(Reduced {
        picture: in_srgb(picture.into_rgba8(), profile)?,
        is_opaque,
        orientation,
        size,
    })
}

pub fn thumbnail(bytes: &[u8]) -> Option<Thumbnail> {
    let reduced = reduced(bytes, EDGE)?;
    let mut upright = DynamicImage::from(reduced.picture);
    upright.apply_orientation(reduced.orientation);
    let encoded = encode(upright, reduced.is_opaque)?;
    let (width, height) = match reduced.size {
        (width, height) if is_turned(reduced.orientation) => (height, width),
        size => size,
    };
    Some(Thumbnail {
        bytes: encoded,
        width,
        height,
    })
}

/// A picture as a card's WebP. It has to be small enough already.
pub fn encode(picture: DynamicImage, is_opaque: bool) -> Option<Vec<u8>> {
    let mut config = WebPConfig::new().ok()?;
    config.quality = 78.0;
    config.method = 2;
    config.alpha_quality = 100;
    let (across, down) = (picture.width(), picture.height());
    let encoded = if is_opaque {
        Encoder::from_rgb(&picture.into_rgb8(), across, down).encode_advanced(&config)
    } else {
        Encoder::from_rgba(&picture.into_rgba8(), across, down).encode_advanced(&config)
    };
    Some(encoded.ok()?.to_vec())
}

/// The five commonest colors, and the share of the picture each color family covers.
pub fn colors(bytes: &[u8]) -> Option<Value> {
    let picture = reduced(bytes, PALETTE_EDGE)?.picture;
    let mut bins: Vec<([u8; 3], u32)> = Vec::new();
    let mut places = HashMap::new();
    let mut covered = [0_u32; FAMILIES.len()];
    for pixel in picture.pixels() {
        let [red, green, blue, _] = pixel.0;
        covered[family_of_pixel(red, green, blue)] += 1;
        let bin = [red >> 4, green >> 4, blue >> 4];
        let place = *places.entry(bin).or_insert_with(|| {
            bins.push((bin, 0));
            bins.len() - 1
        });
        bins[place].1 += 1;
    }
    // Colors as common as each other stay in the order they were met.
    bins.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    let shown = |([red, green, blue], _): &([u8; 3], u32)| {
        let doubled = [red, green, blue].map(|nibble| nibble * 17);
        format!("#{:02x}{:02x}{:02x}", doubled[0], doubled[1], doubled[2])
    };
    let mut palette: Vec<String> = bins.iter().take(5).map(shown).collect();
    let last = palette.last()?.clone();
    palette.resize(5, last);
    let pixels = f64::from(picture.width() * picture.height());
    let mut colors: Vec<(&str, f64)> = FAMILIES
        .into_iter()
        .zip(covered)
        .map(|(family, count)| {
            let share = f64::from(count) / pixels;
            (family, (share * 1000.0 + 0.5).floor() / 1000.0)
        })
        .filter(|(_, coverage)| *coverage >= 0.01)
        .collect();
    colors.sort_by(|left, right| right.1.total_cmp(&left.1));
    let colors: Vec<Value> = colors
        .into_iter()
        .map(|(family, coverage)| json!({ "family": family, "coverage": coverage }))
        .collect();
    Some(json!({ "palette": palette, "colors": colors }))
}
