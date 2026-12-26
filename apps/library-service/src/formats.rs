//! Pictures that the `image` crate cannot read, or only by holding more than this service should:
//! AVIF, SVG, JPEGs in the inks of print, and very large JPEGs and PNGs.

use crate::memory;
use crate::reader::{self, hear, say, Reader};
use base64::prelude::{Engine, BASE64_STANDARD};
use image::metadata::Orientation;
use image::{DynamicImage, GrayAlphaImage, GrayImage, RgbImage, RgbaImage};
use jpeg_decoder::PixelFormat;
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
use png::{ColorType, Transformations};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;
use serde_json::{json, Value};
use std::io::Cursor;
use std::process::ExitCode;
use std::time::Duration;

pub const DRAW: &str = "--draw-picture";

const STACK: usize = 64 * 1024 * 1024;
const LONGEST: Duration = Duration::from_secs(30);

/// The most pixels of a picture that the service holds whole, at up to four bytes each.
pub const MOST_WHOLE: u64 = 100_000_000;
/// The most of any picture, which is made smaller as it is read or held by a process of its own.
pub const MOST: u64 = 500_000_000;

pub fn most_whole() -> u64 {
    if memory::is_limited() {
        MOST
    } else {
        MOST_WHOLE
    }
}

/// A picture as it is stored, or smaller.
pub struct Whole {
    pub picture: DynamicImage,
    pub orientation: Orientation,
    /// What its colors mean, when they are not sRGB.
    pub profile: Option<Vec<u8>>,
    /// Of the stored picture.
    pub size: (u32, u32),
}

impl Whole {
    /// One that is upright and in sRGB already.
    fn ready(picture: DynamicImage, size: (u32, u32)) -> Self {
        Whole {
            picture,
            orientation: Orientation::NoTransforms,
            profile: None,
            size,
        }
    }
}

pub fn is_avif(bytes: &[u8]) -> bool {
    bytes.get(4..8) == Some(b"ftyp")
}

pub fn avif(bytes: &[u8]) -> Option<Whole> {
    let options = heifer::Options::new()
        .with_max_threads(2)
        .with_max_pixels(most_whole())
        .with_fallback_to_coded_color(true);
    let read = heifer::decode_srgb_rgba8(bytes, &options).ok()?;
    let size = (read.width, read.height);
    let has_alpha = read.has_alpha;
    let picture = DynamicImage::from(RgbaImage::from_raw(size.0, size.1, read.data)?);
    let picture = if has_alpha {
        picture
    } else {
        picture.into_rgb8().into()
    };
    Some(Whole::ready(picture, size))
}

/// What a JPEG's header says of how it is stored.
#[derive(Default)]
pub struct Jpeg {
    /// It holds four inks. The `image` crate makes RGB of them without saying so, in colors far
    /// from the printed ones.
    pub is_for_print: bool,
    /// All of it is held at once, however small it is made.
    is_progressive: bool,
    /// Adobe's programs store how little ink there is, where others store how much.
    is_from_adobe: bool,
}

pub fn jpeg(bytes: &[u8]) -> Option<Jpeg> {
    let mut left = bytes.strip_prefix(b"\xff\xd8")?;
    let mut found = Jpeg::default();
    while let [0xff, marker, after @ ..] = left {
        match marker {
            // Filler before a marker.
            0xff => left = &left[1..],
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                found.is_for_print = after.get(7) == Some(&4);
                found.is_progressive = marker & 3 == 2;
                break;
            }
            0xda => break,
            _ => {
                let [high, low, ..] = after else {
                    break;
                };
                let length = usize::from(u16::from_be_bytes([*high, *low]));
                found.is_from_adobe |= *marker == 0xee && after[2..].starts_with(b"Adobe");
                left = after.get(length..).unwrap_or_default();
            }
        }
    }
    Some(found)
}

/// The pixels of a JPEG, up to `times` smaller, and its size.
fn jpeg_pixels(bytes: &[u8], about: &Jpeg, times: f64) -> Option<(DynamicImage, PixelFormat)> {
    let mut decoder = jpeg_decoder::Decoder::new(Cursor::new(bytes));
    decoder.read_info().ok()?;
    let info = decoder.info()?;
    let pixels = u64::from(info.width) * u64::from(info.height);
    let most = if about.is_progressive {
        most_whole()
    } else {
        MOST
    };
    if pixels > most {
        return None;
    }
    let side = |length: u16| (f64::from(length) / times).ceil() as u16;
    let (width, height) = decoder.scale(side(info.width), side(info.height)).ok()?;
    let (width, height) = (u32::from(width), u32::from(height));
    let data = decoder.decode().ok()?;
    let picture = match info.pixel_format {
        PixelFormat::L8 => GrayImage::from_raw(width, height, data)?.into(),
        PixelFormat::RGB24 => RgbImage::from_raw(width, height, data)?.into(),
        // Four inks to a pixel, for now.
        PixelFormat::CMYK32 => RgbaImage::from_raw(width, height, data)?.into(),
        PixelFormat::L16 => return None,
    };
    Some((picture, info.pixel_format))
}

pub fn reduced_jpeg(bytes: &[u8], about: &Jpeg, times: f64) -> Option<DynamicImage> {
    let (picture, format) = jpeg_pixels(bytes, about, times)?;
    (format != PixelFormat::CMYK32).then_some(picture)
}

/// A JPEG of four inks as a screen shows it.
pub fn printed(
    bytes: &[u8],
    about: &Jpeg,
    profile: Option<Vec<u8>>,
    times: f64,
) -> Option<DynamicImage> {
    let (picture, _) = jpeg_pixels(bytes, about, times)?;
    let mut inks = picture.into_rgba8();
    if !about.is_from_adobe {
        for part in inks.iter_mut() {
            *part = 255 - *part;
        }
    }
    let own = profile
        .and_then(|icc| ColorProfile::new_from_slice(&icc).ok())
        .filter(|profile| profile.color_space == DataColorSpace::Cmyk);
    let profile = match own {
        Some(profile) => profile,
        // A usual press, from https://github.com/saucecontrol/Compact-ICC-Profiles (CC0).
        None => ColorProfile::new_from_slice(include_bytes!("print.icc")).ok()?,
    };
    let shown = profile
        .create_transform_8bit(
            Layout::Rgba,
            &ColorProfile::new_srgb(),
            Layout::Rgb,
            TransformOptions::default(),
        )
        .ok()?;
    // Ink on paper is never as dark as a screen, so its darkest is shown as black.
    let mut darkest = [0; 3];
    shown.transform(&[255; 4], &mut darkest).ok()?;
    let light = |value: u8| (f64::from(value) / 255.0).powf(2.2);
    let floor = darkest.map(light).iter().sum::<f64>() / 3.0;
    let deepened: Vec<u8> = (0..=255)
        .map(|value| {
            let light = ((light(value) - floor) / (1.0 - floor)).max(0.0);
            (light.powf(1.0 / 2.2) * 255.0).round() as u8
        })
        .collect();
    let mut picture = RgbImage::new(inks.width(), inks.height());
    shown.transform(&inks, &mut picture).ok()?;
    for part in picture.iter_mut() {
        *part = deepened[usize::from(*part)];
    }
    Some(picture.into())
}

/// A PNG made a whole number of `times` smaller, row by row.
pub fn reduced_png(bytes: &[u8], times: f64) -> Option<DynamicImage> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let (width, height) = (reader.info().width, reader.info().height);
    if reader.info().interlaced || u64::from(width) * u64::from(height) > MOST {
        return None;
    }
    let bands = match reader.output_color_type().0 {
        ColorType::Grayscale => 1,
        ColorType::GrayscaleAlpha => 2,
        ColorType::Rgb => 3,
        ColorType::Rgba => 4,
        ColorType::Indexed => return None,
    };
    let times = (times as u32).max(1);
    let (across, down) = (width.div_ceil(times), height.div_ceil(times));
    let mut small = Vec::with_capacity(across as usize * down as usize * bands);
    let mut sums = vec![0_u64; across as usize * bands];
    // How much of each pixel its colors count for.
    let mut weights = vec![0_u64; across as usize];
    let has_alpha = bands % 2 == 0;
    for row in 1..=height {
        let read = reader.next_row().ok()??;
        for (index, pixel) in read.data().chunks_exact(bands).enumerate() {
            let place = index / times as usize;
            let sum = &mut sums[place * bands..][..bands];
            let weight = if has_alpha {
                u64::from(pixel[bands - 1])
            } else {
                1
            };
            weights[place] += weight;
            for (band, (sum, value)) in sum.iter_mut().zip(pixel).enumerate() {
                let is_alpha = has_alpha && band == bands - 1;
                *sum += u64::from(*value) * if is_alpha { 1 } else { weight };
            }
        }
        if row % times == 0 || row == height {
            let rows = (row - 1) % times + 1;
            for (place, sum) in sums.chunks_exact(bands).enumerate() {
                let pixels = u64::from(rows) * u64::from(times.min(width - place as u32 * times));
                for (band, sum) in sum.iter().enumerate() {
                    let is_alpha = has_alpha && band == bands - 1;
                    let count = if is_alpha { pixels } else { weights[place] };
                    small.push(((sum + count / 2) / count.max(1)) as u8);
                }
            }
            sums.fill(0);
            weights.fill(0);
        }
    }
    Some(match bands {
        1 => GrayImage::from_raw(across, down, small)?.into(),
        2 => GrayAlphaImage::from_raw(across, down, small)?.into(),
        3 => RgbImage::from_raw(across, down, small)?.into(),
        _ => RgbaImage::from_raw(across, down, small)?.into(),
    })
}

pub fn is_drawing(bytes: &[u8]) -> bool {
    let head = bytes[..bytes.len().min(1000)].to_ascii_lowercase();
    head.windows(4).any(|window| window == b"<svg")
}

/// An SVG, whose nesting and effects may take any amount of stack and time. Only for a process
/// that can be given up.
pub fn drawing(bytes: &[u8], times: impl Fn(u32, u32) -> f64) -> Option<Whole> {
    // They are looked for only once there is text to draw.
    let fonts = usvg::FontdbResolver::new(|| {
        let mut fonts = usvg::fontdb::Database::new();
        fonts.load_system_fonts();
        fonts
    });
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            // Files on this computer are not the drawing's to show.
            resolve_string: Box::new(|_, _, _| None),
            ..Default::default()
        },
        font: &fonts,
    };
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default(), &resolvers).ok()?;
    let side = |length: f32| length.round().clamp(1.0, 1e6) as u32;
    let size = (side(tree.size().width()), side(tree.size().height()));
    let scale = (1.0 / times(size.0, size.1)).min(1.0);
    let drawn = |length: u32| ((f64::from(length) * scale).ceil() as u32).max(1);
    let (width, height) = (drawn(size.0), drawn(size.1));
    if u64::from(width) * u64::from(height) > MOST_WHOLE {
        return None;
    }
    let mut pixels = Pixmap::new(width, height)?;
    let fit = Transform::from_scale(
        width as f32 / tree.size().width(),
        height as f32 / tree.size().height(),
    );
    resvg::render(&tree, fit, &mut pixels.as_mut());
    let picture = RgbaImage::from_raw(width, height, pixels.take_demultiplied())?;
    Some(Whole::ready(picture.into(), size))
}

/// The card image of an SVG or of a very large picture, given by its `path` or its `bytes`, or
/// null.
pub async fn small_drawing(source: &Value) -> Value {
    let drawn = async {
        let mut reader = Reader::start(&[DRAW.as_ref()])?;
        reader.say(source).await?;
        reader.hear().await
    };
    match tokio::time::timeout(LONGEST, drawn).await {
        Ok(Ok(drawn)) => drawn,
        _ => Value::Null,
    }
}

/// The process's own side.
pub fn draw_here(small: impl Fn(&[u8]) -> Option<Value> + Send + 'static) -> ExitCode {
    reader::run(STACK, move || {
        let request = hear()?;
        let bytes = match request["path"].as_str() {
            Some(path) => std::fs::read(path).ok()?,
            None => BASE64_STANDARD.decode(request["bytes"].as_str()?).ok()?,
        };
        say(&small(&bytes).unwrap_or(json!(null)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::jpeg::JpegEncoder;
    use image::{ImageFormat, Rgba};

    /// 200 by 130, of squares with an edge of 10.
    fn squares() -> RgbaImage {
        RgbaImage::from_fn(200, 130, |x, y| {
            let (x, y) = ((x / 10) as u8, (y / 10) as u8);
            Rgba([x * 12, y * 19, 90, if x == 3 { 0 } else { 255 }])
        })
    }

    fn png(picture: DynamicImage) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        picture.write_to(&mut bytes, ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn a_large_png_is_averaged_as_it_is_read() {
        let of = |picture| reduced_png(&png(picture), 10.7).unwrap();
        let small = of(squares().into()).into_rgba8();
        assert_eq!(small.dimensions(), (20, 13));
        assert_eq!(small.get_pixel(19, 12), &Rgba([228, 228, 90, 255]));
        assert_eq!(small.get_pixel(3, 1).0[3], 0);
        // The clear squares lend their neighbors no color, and the last ones are cut short.
        let small = reduced_png(&png(squares().into()), 40.0).unwrap();
        assert_eq!(small.width(), 5);
        assert_eq!(
            small.into_rgba8().get_pixel(0, 3),
            &Rgba([12, 228, 90, 191])
        );
        // A block's colors, weighed by its alpha, add up to more than 32 bits hold.
        let white = RgbaImage::from_pixel(292, 292, Rgba([255; 4]));
        let small = reduced_png(&png(white.into()), 292.0).unwrap();
        assert_eq!(small.into_rgba8().get_pixel(0, 0), &Rgba([255; 4]));
        let gray = of(DynamicImage::from(squares()).into_luma16().into());
        assert_eq!((gray.width(), gray.color().channel_count()), (20, 1));
    }

    #[test]
    fn a_large_jpeg_is_made_smaller_but_never_too_small() {
        let picture = DynamicImage::from(squares()).into_rgb8();
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, 95)
            .encode_image(&picture)
            .unwrap();
        let about = jpeg(&bytes).unwrap();
        assert!(!about.is_for_print && !about.is_progressive);
        let small = reduced_jpeg(&bytes, &about, 3.0).unwrap();
        assert_eq!((small.width(), small.height()), (100, 65));
        let corner = small.into_rgb8().get_pixel(97, 62).0;
        for (part, expected) in corner.into_iter().zip([228_u8, 228, 90]) {
            assert!(part.abs_diff(expected) < 8, "{corner:?}");
        }
    }
}
