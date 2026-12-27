//! The small picture a card shows, and the colors search knows an image by, as
//! `packages/jobs/src/thumbnail.ts` makes them. Both give `None` for a picture they cannot
//! read.

use crate::colors::{family_of_pixel, FAMILIES};
use crate::fingerprint::{decoder, in_srgb, is_turned};
use crate::formats::{self, Whole};
use fast_image_resize::{FilterType, IntoImageView, ResizeAlg, ResizeOptions, Resizer};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, RgbImage, Rgba, RgbaImage};
use serde_json::{json, Value};
use std::collections::HashMap;
use webp::{Encoder, WebPConfig};

const EDGE: u32 = 512;
const PALETTE_EDGE: u32 = 64;
/// A larger picture is made smaller as it is read, where its format allows.
const LARGE: u64 = 50_000_000;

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

/// A picture as it is stored, or up to as many times smaller as `times` allows for its size.
fn whole(bytes: &[u8], times: impl Fn(u32, u32) -> f64) -> Option<Whole> {
    if formats::is_drawing(bytes) {
        return formats::drawing(bytes, times);
    }
    if formats::is_avif(bytes) {
        return formats::avif(bytes);
    }
    let mut decoder = decoder(bytes)?;
    let size @ (width, height) = decoder.dimensions();
    if width == 0 || height == 0 {
        return None;
    }
    let orientation = decoder.orientation().ok()?;
    let profile = decoder.icc_profile().ok().flatten();
    let times = times(width, height).max(1.0);
    let pixels = u64::from(width) * u64::from(height);
    let is_large = pixels > LARGE;
    let ready = |picture, profile| Whole {
        picture,
        orientation,
        profile,
        size,
    };
    if let Some(about) = formats::jpeg(bytes) {
        if about.is_for_print {
            let picture = formats::printed(bytes, &about, profile, times)?;
            return Some(ready(picture, None));
        }
        if is_large {
            let picture = formats::reduced_jpeg(bytes, &about, times)?;
            return Some(ready(picture, profile));
        }
    }
    if is_large && bytes.starts_with(b"\x89PNG") {
        if let Some(picture) = formats::reduced_png(bytes, times) {
            return Some(ready(picture, profile));
        }
    }
    if pixels > formats::most_whole() {
        return None;
    }
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    if pixels > formats::MOST_WHOLE && times >= 2.0 {
        let side = |length: u32| (f64::from(length) / times).ceil() as u32;
        picture = picture.thumbnail_exact(side(width), side(height));
    }
    if picture.pixel_type().is_none() {
        picture = picture.into_rgba8().into();
    }
    Some(ready(picture, profile))
}

/// A picture as it is meant to be seen, on white where it is clear, and up to as many times
/// smaller as `times` allows for its size.
pub fn upright(bytes: &[u8], times: impl Fn(u32, u32) -> f64) -> Option<RgbImage> {
    let Whole {
        picture,
        orientation,
        profile,
        ..
    } = whole(bytes, times)?;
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
    let Whole {
        picture,
        orientation,
        profile,
        ..
    } = whole(bytes, |width, height| {
        f64::from(width.min(height)) / f64::from(edge * 2)
    })?;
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
    let Whole {
        mut picture,
        orientation,
        profile,
        size,
    } = whole(bytes, |width, height| {
        f64::from(width.max(height)) / f64::from(edge * 2)
    })?;
    let (width, height) = (picture.width(), picture.height());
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
