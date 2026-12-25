//! Reads PDFs as `packages/jobs/src/pdf.ts` does: each page's own text, the text in its pictures
//! where it has little of its own, and the first page as the card's image. Every file is read in a
//! process of its own.

use crate::database::Library;
use crate::files::Folder;
use crate::log;
use crate::ocr;
use crate::queue::Job;
use crate::reader::{self, hear, say, Reader};
use crate::results;
use crate::text::words;
use crate::thumbnail;
use crate::worker::Stopped;
use crate::writes::new_id;
use base64::prelude::{Engine, BASE64_STANDARD};
use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    interpret_page, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image,
    ImageDrawProps, InterpreterCache, InterpreterSettings, RenderContent, SoftMask,
};
use hayro::hayro_syntax::page::Page;
use hayro::hayro_syntax::LoadPdfError;
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::{Affine, BezPath, Point, Rect};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{render_into, RenderCache, RenderSettings};
use image::{ImageFormat, RgbaImage};
use serde_json::{json, Value};
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;
use unicode_normalization::UnicodeNormalization;

pub const READ_PDF: &str = "--read-pdf";

/// How long the reader may be silent, which it is for one page at most.
const LONGEST: Duration = Duration::from_secs(120);
const STACK: usize = 64 * 1024 * 1024;
const CARD_EDGE: f64 = 512.0;
const MOST_EDGE: f64 = 8192.0;
const MOST_PIXELS: f64 = 16_777_216.0;
/// A page with fewer characters of its own than this may say more in its pictures.
const FEW_CHARACTERS: usize = 500;

/// The PDF's text, or `None` when only the worker might be able to read it.
pub async fn read(
    library: &Library,
    job: &Job,
    item: &Value,
    request: &Value,
) -> Result<Option<Value>, Stopped> {
    let folder = library
        .database_path
        .with_file_name(format!(".inkling-page-{}", new_id()?));
    let folder = Folder::new(folder);
    std::fs::create_dir(&folder.path).map_err(|error| error.to_string())?;
    let picture = folder.path.join("page.png");
    let mut asked = request.clone();
    asked["picture"] = json!(picture);
    let unread = |error: &String| log::failed("a PDF could not be read here", error);
    let mut reader = match open(&asked).await {
        Ok(reader) => reader,
        Err(error) => {
            unread(&error);
            return Ok(None);
        }
    };
    loop {
        let event = match hear_from(&mut reader).await {
            Ok(event) => event,
            Err(error) => {
                unread(&error);
                return Ok(None);
            }
        };
        match event["_tag"].as_str() {
            Some("Text") => return Ok(Some(event)),
            Some("Refused") => {
                let reason = event["reason"].as_str().unwrap_or_default();
                return Err(reason.to_string().into());
            }
            Some("Picture") => {
                let shown = json!({ "path": picture });
                let text = ocr::recognize(library, shown).await?;
                if let Err(error) = reader.say(&text).await {
                    unread(&error);
                    return Ok(None);
                }
            }
            _ => told(library, job, item, &event).await,
        }
    }
}

/// Keeps what a reader or the worker tells of a PDF on the way.
pub async fn told(library: &Library, job: &Job, item: &Value, event: &Value) {
    match event["_tag"].as_str() {
        Some("Progress") => {
            let number = |name: &str| event[name].as_i64().unwrap_or_default();
            let message = event["message"].as_str().unwrap_or_default();
            let _ = job.progress(library, number("current"), number("total"), message);
        }
        // A card image that cannot be stored must not cost the PDF its text.
        Some("FirstPage") => {
            let id = item["id"].as_str().unwrap_or_default();
            let page = &event["thumbnail"];
            let _ = results::store_thumbnail(library, id, "pdf", page, false).await;
        }
        _ => {}
    }
}

/// The first page as a card's image, or `None` when only the worker might be able to draw it.
pub async fn first_page(file: &Value) -> Option<Value> {
    let mut request = file.clone();
    request["firstPageThumbnail"] = json!(true);
    request["onlyFirstPage"] = json!(true);
    let mut reader = open(&request).await.ok()?;
    let mut event = hear_from(&mut reader).await.ok()?;
    (event["_tag"] == "FirstPage").then(|| event["thumbnail"].take())
}

async fn open(request: &Value) -> Result<Reader, String> {
    let mut reader = Reader::start(&[READ_PDF.as_ref()])?;
    reader.say(request).await?;
    Ok(reader)
}

async fn hear_from(reader: &mut Reader) -> Result<Value, String> {
    let heard = tokio::time::timeout(LONGEST, reader.hear()).await;
    heard.map_err(|_| "it took too long".to_string())?
}

/// The process's own side.
pub fn read_here() -> ExitCode {
    reader::run(STACK, || {
        let request = hear()?;
        let bytes = std::fs::read(request["path"].as_str()?).ok()?;
        let pdf = match Pdf::new(bytes) {
            Ok(pdf) => pdf,
            // The worker has no password for it either.
            Err(LoadPdfError::Decryption(_)) => {
                return say(&json!({ "_tag": "Refused", "reason": "No password given" }));
            }
            Err(LoadPdfError::Invalid) => return None,
        };
        let first = pdf.pages().first()?;
        if request["firstPageThumbnail"] == true {
            if let Some(bytes) = card_image(first) {
                let thumbnail = json!({ "bytes": BASE64_STANDARD.encode(bytes) });
                say(&json!({ "_tag": "FirstPage", "thumbnail": thumbnail }))?;
            }
        }
        if request["onlyFirstPage"] == true {
            return Some(());
        }
        say(&text_of(&pdf, Path::new(request["picture"].as_str()?))?)
    })
}

fn text_of(pdf: &Pdf, picture: &Path) -> Option<Value> {
    let total = pdf.pages().len();
    let fonts = InterpreterCache::new();
    let mut texts = Vec::new();
    let mut has_recognized = false;
    let progress = |current: usize, message: &str| {
        say(&json!({
            "_tag": "Progress", "current": current, "total": total, "message": message,
        }))
    };
    for (index, page) in pdf.pages().iter().enumerate() {
        let (mut text, has_picture) = own_text(page, &fonts);
        let is_short = text.encode_utf16().count() < FEW_CHARACTERS;
        if text.is_empty() || (is_short && has_picture) {
            progress(index, &format!("OCR page {} of {total}", index + 1))?;
            draw_for_reading(page)?
                .save_with_format(picture, ImageFormat::Png)
                .ok()?;
            say(&json!({ "_tag": "Picture" }))?;
            let recognized = one_line(hear()?.as_str()?);
            if !recognized.is_empty() {
                has_recognized = true;
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&recognized);
            }
        }
        let message = if text.is_empty() {
            "No text found"
        } else {
            "Reading PDF text"
        };
        progress(index + 1, message)?;
        if !text.is_empty() {
            texts.push(text);
        }
    }
    let engine = if has_recognized {
        "pdf-text+tesseract.js"
    } else {
        "pdf-text"
    };
    Some(json!({
        "_tag": "Text", "text": texts.join("\n\n"), "engine": engine, "pageCount": total,
    }))
}

fn one_line(text: &str) -> String {
    words(text).collect::<Vec<_>>().join(" ")
}

/// The page at a size, on white, or `None` when it has none that can be drawn.
fn draw(page: &Page, scale: impl FnOnce(f64, f64) -> f64) -> Option<RgbaImage> {
    let (width, height) = page.render_dimensions();
    let (width, height) = (f64::from(width), f64::from(height));
    let scale = scale(width, height);
    let side = |length: f64| {
        let length = (length * scale).round();
        length
            .is_finite()
            .then(|| length.clamp(1.0, MOST_EDGE) as u16)
    };
    let (across, down) = (side(width)?, side(height)?);
    let mut context = RenderContext::new(across, down);
    render_into(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &mut context,
        Affine::scale(scale) * page.initial_transform(true).to_kurbo(),
    );
    context.flush();
    let mut drawn = Pixmap::new(across, down);
    context.render_with(
        &mut drawn,
        &mut Resources::default(),
        RasterizerSettings {
            target_init: TargetInit::Clear(WHITE),
            ..Default::default()
        },
    );
    let pixels = drawn.data_as_u8_slice().to_vec();
    RgbaImage::from_raw(across.into(), down.into(), pixels)
}

fn card_image(page: &Page) -> Option<Vec<u8>> {
    let drawn = draw(page, |width, height| CARD_EDGE / width.max(height))?;
    thumbnail::encode(drawn.into(), true)
}

/// Twice its printed size, or as large as may be, so small print can be read.
fn draw_for_reading(page: &Page) -> Option<RgbaImage> {
    draw(page, |width, height| {
        let most = (MOST_PIXELS / (width * height)).sqrt();
        2.0_f64.min(MOST_EDGE / width.max(height)).min(most)
    })
}

/// The page's own text on one line, and whether it shows a picture.
fn own_text<'a>(page: &Page<'a>, fonts: &InterpreterCache<'a>) -> (String, bool) {
    let (width, height) = page.render_dimensions();
    let settings = InterpreterSettings {
        render_content: RenderContent::PAGE,
        ..InterpreterSettings::default()
    };
    let shown = Rect::new(0.0, 0.0, width.into(), height.into());
    let mut context = Context::new(
        page.initial_transform(true).to_kurbo(),
        shown,
        fonts,
        page.xref(),
        settings,
    );
    let mut writing = Writing::on(shown);
    interpret_page(page, &mut context, &mut writing);
    (writing.finish(), writing.has_picture)
}

/// Collects what a page writes in the order it writes it, with a space wherever a letter does not
/// follow on from the last.
struct Writing {
    page: Rect,
    text: String,
    /// A line's letters of a right-to-left script. Many PDFs place them from left to right, and
    /// they then read from the last to the first.
    right_to_left: Vec<(String, Placed)>,
    last: Option<Placed>,
    has_picture: bool,
}

#[derive(Clone, Copy)]
struct Placed {
    start: Point,
    end: Point,
    size: f64,
}

/// Hebrew and Arabic, with the shapes their letters take within a word.
fn is_right_to_left(text: &str) -> bool {
    let is_one = |c| {
        matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}')
            && !c.is_numeric()
    };
    text.chars().any(is_one)
}

/// Joined letters such as `ﬁ`, and the shapes of Arabic ones, as the letters a search has.
fn as_typed(text: &str) -> String {
    let is_shape = |c: char| matches!(c, '\u{fb00}'..='\u{fdff}' | '\u{fe70}'..='\u{fefe}');
    if text.contains(is_shape) {
        text.nfkc().collect()
    } else {
        text.to_string()
    }
}

impl Placed {
    /// How far one point is beyond another in the direction of this letter.
    fn along(&self, from: Point, to: Point) -> f64 {
        let line = self.end - self.start;
        (to - from).dot(line) / line.hypot().max(1e-6)
    }

    fn is_on_line_of(&self, last: &Placed) -> bool {
        let line = self.end - self.start;
        let across = (self.start - last.end).cross(line) / line.hypot().max(1e-6);
        across.abs() < 0.5 * self.size
    }

    /// Whether `to` is where a letter after `from` would be.
    fn is_near(&self, from: Point, to: Point) -> bool {
        (-0.6..0.15).contains(&(self.along(from, to) / self.size))
    }
}

impl Writing {
    fn on(page: Rect) -> Self {
        Self {
            page,
            text: String::new(),
            right_to_left: Vec::new(),
            last: None,
            has_picture: false,
        }
    }

    fn letter(&mut self, text: &str, placed: Placed) {
        // Printers' marks and cut-off lines run past the page's edge, where nobody reads them.
        if !self.page.inflate(1.0, 1.0).contains(placed.start) {
            return;
        }
        let text = as_typed(text);
        let is_right_to_left = is_right_to_left(&text);
        let is_blank = words(&text).next().is_none();
        if let Some(last) = self.last.replace(placed) {
            let is_on_line = placed.is_on_line_of(&last);
            let follows = placed.is_near(last.end, placed.start)
                || (is_right_to_left && placed.is_near(placed.end, last.start));
            if !is_on_line || !(is_blank || is_right_to_left) {
                self.finish_line();
            }
            if !is_on_line || !follows {
                self.push(" ", placed);
            }
        }
        if is_right_to_left {
            self.right_to_left.push((text, placed));
        } else {
            self.push(&text, placed);
        }
    }

    /// Adds to the right-to-left letters while there are any, or to the text.
    fn push(&mut self, text: &str, placed: Placed) {
        if self.right_to_left.is_empty() {
            self.text.push_str(text);
        } else {
            self.right_to_left.push((text.to_string(), placed));
        }
    }

    fn finish_line(&mut self) {
        let mut letters = std::mem::take(&mut self.right_to_left);
        if let [(_, first), .., (_, last)] = letters.as_slice() {
            if first.along(first.start, last.start) > 0.0 {
                letters.reverse();
            }
        }
        self.text.extend(letters.into_iter().map(|(text, _)| text));
    }

    fn finish(&mut self) -> String {
        self.finish_line();
        one_line(&self.text)
    }
}

impl<'a> Device<'a> for Writing {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            let width = match &**glyph {
                Glyph::Outline(glyph) => glyph.advance_width(),
                Glyph::Type3(glyph) => glyph.advance_width(),
            };
            let place = props.transform * glyph.transform();
            let [_, _, up, over, ..] = place.as_coeffs();
            let placed = Placed {
                start: place * Point::ZERO,
                end: place * Point::new(width.unwrap_or(500.0).into(), 0.0),
                // Letters are drawn a thousand units high.
                size: (up.hypot(over) * 1000.0).max(0.01),
            };
            match glyph.as_unicode() {
                Some(BfString::Char(letter)) => {
                    self.letter(letter.encode_utf8(&mut [0; 4]), placed);
                }
                Some(BfString::String(letters)) => self.letter(&letters, placed),
                None => self.last = Some(placed),
            }
        }
    }

    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {
        self.has_picture = true;
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes each piece ten wide at its place, in a direction given as a unit vector.
    fn written(pieces: &[(&str, f64, f64)], (across, down): (f64, f64)) -> String {
        let mut writing = Writing::on(Rect::new(-200.0, -200.0, 200.0, 200.0));
        for (text, along, line) in pieces {
            let start = Point::new(along * across - line * down, along * down + line * across);
            let end = Point::new(start.x + 10.0 * across, start.y + 10.0 * down);
            let size = 20.0;
            writing.letter(text, Placed { start, end, size });
        }
        writing.finish()
    }

    #[test]
    fn letters_that_follow_on_make_a_word() {
        let pieces = [
            ("a", 0.0, 0.0),
            ("\u{fb01}", 11.0, 0.0),
            ("b", 40.0, 0.0),
            ("c", 0.0, 24.0),
            (" ", 10.0, 24.0),
            ("d", 20.0, 24.0),
            ("past the edge", 300.0, 24.0),
        ];
        for direction in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)] {
            assert_eq!(written(&pieces, direction), "afi b c d");
        }
    }

    #[test]
    fn right_to_left_words_read_the_same_however_they_are_placed() {
        let right = (1.0, 0.0);
        // "שלום עולם 7"
        let from_left = [
            ("7", 0.0, 0.0),
            (" ", 10.0, 0.0),
            ("ם", 20.0, 0.0),
            ("ל", 30.0, 0.0),
            ("ו", 40.0, 0.0),
            ("ע", 50.0, 0.0),
            ("ם", 70.0, 0.0),
            ("ו", 80.0, 0.0),
            ("ל", 90.0, 0.0),
            ("ש", 100.0, 0.0),
        ];
        assert_eq!(written(&from_left, right), "7 שלום עולם");
        let from_right = [
            ("ש", 100.0, 0.0),
            ("ל", 90.0, 0.0),
            ("ו", 80.0, 0.0),
            ("ם", 70.0, 0.0),
            ("ע", 50.0, 0.0),
            ("ו", 40.0, 0.0),
            ("ל", 30.0, 0.0),
            ("ם", 20.0, 0.0),
            ("\u{fefb}", 0.0, 24.0),
        ];
        assert_eq!(written(&from_right, right), "שלום עולם لا");
    }
}
