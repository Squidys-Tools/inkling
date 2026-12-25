//! Reads the text in pictures as `packages/jobs/src/ocr.ts` does, with the same engine and the
//! same English model. Each picture is read in a process of its own, since it can take hundreds of
//! megabytes and the engine is C++.

use crate::database::Library;
use crate::log;
use crate::reader::{self, hear, say, Reader};
use crate::text::{trim, words};
use crate::thumbnail;
use crate::worker::Stopped;
use fast_image_resize::Resizer;
use flate2::read::GzDecoder;
use image::imageops::grayscale;
use image::{DynamicImage, Rgb, RgbImage};
use serde_json::{json, Value};
use std::ffi::OsStr;
use std::io::Read;
use std::process::ExitCode;
use std::sync::LazyLock;
use tokio::sync::Semaphore;
use xberg_tesseract::{TessPageSegMode, TesseractAPI, TesseractError};

pub const READ_TEXT: &str = "--read-text";

const STACK: usize = 64 * 1024 * 1024;
/// Larger pictures are read at this size. Of real photos, reads at 12 megapixels and at full size
/// found fewer words and took far longer.
const PIXELS: f64 = 6_000_000.0;
/// A page's whole screenshot at that size loses its words, so a picture longer than 16:9 keeps the
/// short edge that a 16:9 one has at it.
const SHORT_EDGE: f64 = 1837.0;
const MOST_PIXELS: f64 = 33_554_432.0;

/// Each is read on one core.
static READING: LazyLock<Semaphore> = LazyLock::new(|| {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    Semaphore::new((cores / 3).clamp(2, 4))
});

/// The text in a picture, empty when it shows none.
pub async fn recognize(library: &Library, file: Value) -> Result<Value, Stopped> {
    if let Some(model) = &library.programs.text_model {
        match read(model.as_os_str(), &file).await {
            Ok(text) if text.is_string() => return Ok(text),
            Ok(_) => return Err(Stopped::unreadable()),
            Err(error) => log::failed("a picture's text could not be read here", &error),
        }
    }
    library.worker.ask("recognizeImage", file).await
}

async fn read(model: &OsStr, file: &Value) -> Result<Value, String> {
    let _turn = READING.acquire().await.map_err(|error| error.to_string())?;
    let mut reader = Reader::start(&[READ_TEXT.as_ref(), model])?;
    reader.say(file).await?;
    Ok(reader.hear().await?["text"].take())
}

/// The process's own side.
pub fn read_here(model: Option<std::ffi::OsString>) -> ExitCode {
    reader::run(STACK, move || {
        let request = hear()?;
        let bytes = std::fs::read(request["path"].as_str()?).ok()?;
        let Some(picture) = thumbnail::upright(&bytes, |width, height| 1.0 / scale(width, height))
            .and_then(readable)
        else {
            return say(&json!({}));
        };
        drop(bytes);
        let mut data = Vec::new();
        let model = std::fs::File::open(model?).ok()?;
        GzDecoder::new(model).read_to_end(&mut data).ok()?;
        let engine = TesseractAPI::new().ok()?;
        const NEURAL: i32 = 1;
        engine
            .init_5(&data, data.len() as i32, "eng", NEURAL, &[])
            .ok()?;
        let text = text_of(&picture, |picture, mode| pass(&engine, picture, mode)).ok()?;
        say(&json!({ "text": text }))
    })
}

/// How much larger a picture is read than it is.
fn scale(width: u32, height: u32) -> f64 {
    let (width, height) = (f64::from(width), f64::from(height));
    let pixels = width * height;
    let scale = (PIXELS / pixels).sqrt().max(SHORT_EDGE / width.min(height));
    scale.min((MOST_PIXELS / pixels).sqrt())
}

fn readable(picture: RgbImage) -> Option<RgbImage> {
    let scale = scale(picture.width(), picture.height());
    if scale >= 1.0 {
        return Some(picture);
    }
    let side = |length| ((f64::from(length) * scale) as u32).max(1);
    let picture = DynamicImage::from(picture);
    let (width, height) = (side(picture.width()), side(picture.height()));
    let mut small = DynamicImage::new(width, height, picture.color());
    Resizer::new().resize(&picture, &mut small, None).ok()?;
    Some(small.into_rgb8())
}

struct Found {
    text: String,
    confidence: i32,
}

fn pass(
    engine: &TesseractAPI,
    picture: &RgbImage,
    mode: TessPageSegMode,
) -> Result<Found, TesseractError> {
    let (width, height) = (picture.width() as i32, picture.height() as i32);
    engine.set_page_seg_mode(mode)?;
    engine.set_image(picture.as_raw(), width, height, 3, width * 3)?;
    engine.recognize()?;
    Ok(Found {
        text: trim(&engine.get_utf8_text()?).to_string(),
        confidence: engine.mean_text_conf()?,
    })
}

#[derive(Default)]
struct Best {
    text: String,
    words: usize,
    confidence: i32,
    quality: f64,
}

impl Best {
    fn consider(&mut self, found: Found) {
        let count = words(&found.text).count();
        let quality = f64::from(found.confidence) * (count as f64 + 1.0).log2();
        if count > 0 && (self.words == 0 || quality > self.quality) {
            *self = Best {
                text: found.text,
                words: count,
                confidence: found.confidence,
                quality,
            };
        }
    }

    fn is_clear(&self) -> bool {
        self.words >= 8 && self.confidence >= 70
    }
}

/// Reads a picture in one way after another until its text comes out clear.
fn text_of<E>(
    picture: &RgbImage,
    pass: impl Fn(&RgbImage, TessPageSegMode) -> Result<Found, E>,
) -> Result<String, E> {
    use TessPageSegMode::{PSM_AUTO, PSM_SINGLE_BLOCK, PSM_SINGLE_LINE};
    let mut best = Best::default();
    for mode in [PSM_AUTO, PSM_SINGLE_BLOCK, PSM_SINGLE_LINE] {
        best.consider(pass(picture, mode)?);
        if best.is_clear() {
            return Ok(best.text);
        }
    }
    if best.words == 0 || best.confidence < 70 {
        best.consider(pass(&in_high_contrast(picture), PSM_SINGLE_BLOCK)?);
    }
    // Most photos have no text, and give a stray word or noise. Straightening needs some real text
    // to work with, and costs six more passes.
    if !best.is_clear() && best.words >= 2 && best.confidence >= 30 {
        for angle in [-15.0, -10.0, -5.0, 5.0, 10.0, 15.0] {
            best.consider(pass(&turned(picture, angle), PSM_SINGLE_BLOCK)?);
        }
    }
    Ok(best.text)
}

fn in_high_contrast(picture: &RgbImage) -> RgbImage {
    let mut gray = grayscale(picture);
    for pixel in gray.iter_mut() {
        *pixel = if *pixel >= 225 { 255 } else { 0 };
    }
    DynamicImage::from(gray).into_rgb8()
}

/// The picture turned clockwise, on white wide enough to hold it.
fn turned(picture: &RgbImage, degrees: f32) -> RgbImage {
    let (sine, cosine) = degrees.to_radians().sin_cos();
    let (width, height) = (picture.width() as f32, picture.height() as f32);
    // Short of the next pixel by more than rounding.
    let whole = |length: f32| (length - 0.01).ceil();
    let across = whole(width * cosine.abs() + height * sine.abs());
    let down = whole(width * sine.abs() + height * cosine.abs());
    let at = |x: f32, y: f32| {
        let is_inside = x >= 0.0 && y >= 0.0 && x < width && y < height;
        let pixel = is_inside.then(|| picture.get_pixel(x as u32, y as u32).0);
        pixel.unwrap_or([255; 3]).map(f32::from)
    };
    RgbImage::from_fn(across as u32, down as u32, |x, y| {
        let (x, y) = (x as f32 + 0.5 - across / 2.0, y as f32 + 0.5 - down / 2.0);
        let from_x = x * cosine + y * sine + width / 2.0 - 0.5;
        let from_y = y * cosine - x * sine + height / 2.0 - 0.5;
        let (left, top) = (from_x.floor(), from_y.floor());
        let (right_share, low_share) = (from_x - left, from_y - top);
        let corners = [
            (at(left, top), (1.0 - right_share) * (1.0 - low_share)),
            (at(left + 1.0, top), right_share * (1.0 - low_share)),
            (at(left, top + 1.0), (1.0 - right_share) * low_share),
            (at(left + 1.0, top + 1.0), right_share * low_share),
        ];
        Rgb([0, 1, 2].map(|channel| {
            let mixed: f32 = corners.iter().map(|(at, share)| at[channel] * share).sum();
            mixed.round() as u8
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Runs the passes over these answers, and says how many it took.
    fn read(answers: &[(&str, i32)]) -> (String, usize) {
        let left = RefCell::new(answers.iter());
        let text = text_of(&RgbImage::new(8, 8), |_, _| {
            let (text, confidence) = *left.borrow_mut().next().unwrap_or(&("", 0));
            let text = text.to_string();
            Ok::<_, ()>(Found { text, confidence })
        });
        (text.unwrap(), answers.len() - left.into_inner().len())
    }

    #[test]
    fn a_picture_is_read_until_its_text_is_clear() {
        let clear = "one two three four five six seven eight";
        assert_eq!(read(&[(clear, 90), ("no", 99)]), (clear.to_string(), 1));
        // Few words, but sure ones, need no more contrast. They may still stand askew.
        let sure = [("two words", 90), ("", 0), ("", 0), ("", 0), (clear, 71)];
        assert_eq!(read(&sure), (clear.to_string(), 5));
        // Noise is not worth turning.
        let noise = [("x", 20), ("", 0), ("", 0), ("", 0), (clear, 99)];
        assert_eq!(read(&noise), ("x".to_string(), 4));
    }

    #[test]
    fn a_picture_is_turned_clockwise_on_white() {
        let mut picture = RgbImage::from_pixel(40, 20, Rgb([0; 3]));
        picture.put_pixel(39, 0, Rgb([200, 0, 0]));
        let upright = turned(&picture, 90.0);
        assert_eq!((upright.width(), upright.height()), (20, 40));
        let red = upright
            .enumerate_pixels()
            .max_by_key(|(_, _, pixel)| pixel.0[0]);
        let (x, y, _) = red.unwrap();
        assert_eq!((x, y), (19, 39));
        assert_eq!(turned(&picture, 45.0).get_pixel(0, 0).0, [255; 3]);
    }
}
