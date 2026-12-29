//! The frame a card or item draws its picture in.

use inkling_app_state::{InklingApp, Pictures, picture_path};
use inkling_protocol::LibraryCard;
use rune::{El, SurfaceFit, col, el};

/// The widest a card gets, so a picture is decoded sharp at any column width.
const CARD_WIDTH: f32 = 360.0;

/// The size a book's own cover is drawn at, `height` points tall. `None` when the book has no
/// picture, or has one too wide to be a cover, such as a shop's banner.
pub(crate) fn book_cover_size(card: &LibraryCard, height: f32) -> Option<[f32; 2]> {
    picture_path(card)?;
    let side = |value: &Option<serde_json::Value>| value.as_ref()?.as_u64();
    let shape = match (
        side(&card.metadata.media_width),
        side(&card.metadata.media_height),
    ) {
        (Some(width), Some(tall)) if width > 0 && tall > 0 => {
            #[allow(clippy::cast_precision_loss)]
            let shape = width as f32 / tall as f32;
            shape
        }
        // Covers kept without their size are drawn as most books are shaped.
        _ => 2.0 / 3.0,
    };
    (shape < 1.0).then(|| [height * shape.max(0.55), height])
}

/// `card`'s picture, `height` points tall, or `placeholder` while there is none to draw.
/// Draw `over` on top of it, such as a play button.
pub fn picture_frame(
    card: &LibraryCard,
    pictures: &Pictures,
    height: f32,
    over: Option<El>,
    placeholder: El,
) -> El {
    picture_frame_rounded(card, pictures, height, 10.0, over, placeholder)
}

/// Same as [`picture_frame`], with an explicit corner radius (e.g. `16.0` for full-bleed image cards).
pub fn picture_frame_rounded(
    card: &LibraryCard,
    pictures: &Pictures,
    height: f32,
    radius: f32,
    over: Option<El>,
    placeholder: El,
) -> El {
    let Some(path) = picture_path(card) else {
        return placeholder;
    };
    let inner = match pictures.get(path) {
        Some(pixels) => {
            let mut drawn = col()
                .w_full()
                .h(height)
                .radius(radius)
                .center()
                .pixels_fit(&pixels, SurfaceFit::Fill);
            if let Some(over) = over {
                drawn = drawn.child(over);
            }
            drawn
        }
        None => placeholder,
    };
    let path = path.to_owned();
    el().w_full()
        .key(format!("picture-{path}"))
        .on_visible(move |app: &mut InklingApp, visible, _| {
            if visible {
                app.pictures.show(&path, [CARD_WIDTH, height]);
            } else {
                app.pictures.hide(&path);
            }
        })
        .child(inner)
}
