//! The frame a card or item draws its picture in.

use inkling_app_state::{InklingApp, Pictures, picture_path};
use inkling_protocol::LibraryCard;
use inkling_rune_kit::InklingTokens;
use rune::{El, SurfaceFit, col, el, row, text};
use rune_kit::Kit;
use serde_json::Value;

/// The widest a card gets, so a picture is decoded sharp at any column width.
pub(crate) const CARD_WIDTH: f32 = 360.0;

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

/// A picture the library keeps for a post: its kind and its path inside the library.
struct PostPicture<'a> {
    kind: &'a str,
    path: &'a str,
}

/// The pictures of `list` that are in `card`'s own folder. Metadata can come from anywhere,
/// so no other path is opened.
fn post_pictures<'a>(card: &LibraryCard, list: Option<&'a Value>) -> Vec<PostPicture<'a>> {
    list.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|picture| {
            Some(PostPicture {
                kind: picture["kind"].as_str().unwrap_or("photo"),
                path: own_file(card, picture.get("path"))?,
            })
        })
        .take(4)
        .collect()
}

/// Whether there is a grid of pictures to draw for `list`.
pub(crate) fn has_post_pictures(card: &LibraryCard, list: Option<&Value>) -> bool {
    !post_pictures(card, list).is_empty()
}

/// The pictures of a post laid out as X does: side by side for two, one beside two for three,
/// and in a square for four. `None` when the library keeps none.
pub(crate) fn post_picture_grid(
    card: &LibraryCard,
    list: Option<&Value>,
    pictures: &Pictures,
    [width, height]: [f32; 2],
    k: &Kit,
) -> Option<El> {
    let kept = post_pictures(card, list);
    let count = kept.len();
    let half = (height - GAP) / 2.0;
    let cell = |at: usize, tall: f32| {
        let wide = if count == 1 { width } else { width / 2.0 };
        grid_cell(&kept[at], at, count, pictures, [wide, tall], k)
    };
    let pair = |top: El, bottom: El| col().grow(1.0).min_w(0.0).gap(GAP).child(top).child(bottom);
    let across = |cells: Vec<El>| row().w_full().gap(GAP).children(cells);
    Some(match count {
        0 => return None,
        1 => across(vec![cell(0, height)]),
        2 => across(vec![cell(0, height), cell(1, height)]),
        3 => across(vec![cell(0, height), pair(cell(1, half), cell(2, half))]),
        _ => col()
            .w_full()
            .gap(GAP)
            .child(across(vec![cell(0, half), cell(1, half)]))
            .child(across(vec![cell(2, half), cell(3, half)])),
    })
}

/// The space between a post's pictures.
const GAP: f32 = 2.0;

fn grid_cell(
    picture: &PostPicture,
    at: usize,
    count: usize,
    pictures: &Pictures,
    size: [f32; 2],
    k: &Kit,
) -> El {
    let t = k.ext::<InklingTokens>();
    let height = size[1];
    let mark = match picture.kind {
        "video" => Some("▶ Video"),
        "gif" => Some("GIF"),
        _ => None,
    };
    let mut inner = col().w_full().h(height);
    if let Some(pixels) = pictures.get(picture.path) {
        inner = inner.pixels_fit(&pixels, SurfaceFit::Fill);
    } else {
        inner = inner.fill(t.hover);
    }
    let inner = inner.children(mark.map(|mark| {
        row().w_full().px(6.0).py(6.0).child(
            row().px(6.0).py(2.0).radius(6.0).fill(t.surface).child(
                text(mark)
                    .font(inkling_rune_kit::sized(k.ty.small_medium, 11.0))
                    .color(t.ink_strong),
            ),
        )
    }));
    let path = picture.path.to_owned();
    el().grow(1.0)
        .min_w(0.0)
        .h(height)
        .key(format!("picture-{path}"))
        .label(format!("Picture {} of {count}", at + 1))
        .on_visible(move |app: &mut InklingApp, visible, _| {
            if visible {
                app.pictures.show(&path, size);
            } else {
                app.pictures.hide(&path);
            }
        })
        .child(inner)
}

/// Whether `path` names a file in `card`'s own folder. Metadata can come from anywhere, so
/// no other path is opened.
pub(crate) fn own_file<'a>(card: &LibraryCard, path: Option<&'a Value>) -> Option<&'a str> {
    let path = path?.as_str()?;
    let name = path.strip_prefix(&format!("assets/items/{}/", card.id))?;
    (!name.contains(['/', '\\']) && name != "..").then_some(path)
}

/// The picture at `path` filling a box of `size` points with rounded corners, over
/// `placeholder`'s color while it loads.
pub(crate) fn kept_picture(
    path: &str,
    pictures: &Pictures,
    size: [f32; 2],
    radius: f32,
    k: &Kit,
) -> El {
    let t = k.ext::<InklingTokens>();
    let mut inner = col().w_full().h(size[1]).radius(radius);
    inner = match pictures.get(path) {
        Some(pixels) => inner.pixels_fit(&pixels, SurfaceFit::Fill),
        None => inner.fill(t.hover),
    };
    let path = path.to_owned();
    el().w_full()
        .h(size[1])
        .key(format!("picture-{path}"))
        .on_visible(move |app: &mut InklingApp, visible, _| {
            if visible {
                app.pictures.show(&path, size);
            } else {
                app.pictures.hide(&path);
            }
        })
        .child(inner)
}
