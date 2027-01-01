//! A PDF's pages drawn as pictures, to read them on screen.

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};

use crate::MAX_PDF_BYTES;

/// The longest side a page is drawn at, so a strange page cannot take all memory.
const MAX_SIDE: f32 = 4096.0;

/// A PDF held open to draw its pages.
pub struct Pages {
    pdf: Pdf,
}

impl std::fmt::Debug for Pages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pages").finish_non_exhaustive()
    }
}

/// One page as opaque RGBA pixels.
#[derive(Debug, Clone)]
pub struct Drawn {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Pages {
    /// `None` when the file is too large or cannot be read as a PDF.
    #[must_use]
    pub fn open(bytes: Vec<u8>) -> Option<Self> {
        if bytes.len() > MAX_PDF_BYTES {
            return None;
        }
        let pdf = Pdf::new(bytes).ok()?;
        (!pdf.pages().is_empty()).then_some(Self { pdf })
    }

    /// The width and height of every page, in points.
    #[must_use]
    pub fn sizes(&self) -> Vec<[f32; 2]> {
        self.pdf
            .pages()
            .iter()
            .map(|page| {
                let (width, height) = page.render_dimensions();
                [width.max(1.0), height.max(1.0)]
            })
            .collect()
    }

    /// Page `index`, counted from 0, drawn `width` pixels wide or as near as fits.
    #[must_use]
    #[allow(
        clippy::cast_precision_loss,
        reason = "a page is a few thousand pixels wide at most"
    )]
    pub fn draw(&self, index: usize, width: u32) -> Option<Drawn> {
        let page = self.pdf.pages().get(index)?;
        let (w, h) = page.render_dimensions();
        let scale = (width as f32 / w.max(1.0)).min(MAX_SIDE / w.max(h).max(1.0));
        let pixmap = render(
            page,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            },
        );
        let (width, height) = (u32::from(pixmap.width()), u32::from(pixmap.height()));
        if width == 0 || height == 0 {
            return None;
        }
        Some(Drawn {
            width,
            height,
            rgba: pixmap.data_as_u8_slice().to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tall page and a wide one, both blank.
    const TWO_PAGES: &[u8] = b"%PDF-1.4
1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj
2 0 obj<</Type/Pages/Kids[3 0 R 4 0 R]/Count 2>>endobj
3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 300]>>endobj
4 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 200]>>endobj
trailer<</Root 1 0 R>>
%%EOF";

    #[test]
    fn a_page_is_drawn_at_the_width_asked_for() {
        let bytes = TWO_PAGES.to_vec();
        let pages = Pages::open(bytes).expect("a PDF");
        assert_eq!(pages.sizes().len(), 2);
        let [width, height] = pages.sizes()[0];
        let drawn = pages.draw(0, 300).expect("a page");
        assert_eq!(drawn.width, 300);
        assert_eq!(drawn.rgba.len(), 300 * drawn.height as usize * 4);
        #[allow(clippy::cast_precision_loss)]
        let ratio = drawn.height as f32 / 300.0;
        assert!((ratio - height / width).abs() < 0.01);
        assert!(pages.draw(2, 300).is_none());
        assert!(Pages::open(b"not a pdf".to_vec()).is_none());
    }
}
