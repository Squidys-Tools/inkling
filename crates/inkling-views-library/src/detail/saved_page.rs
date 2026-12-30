//! An open item shown as what was saved: a post as its post, a link or file as its page.

use super::source_actions::open_link;
use crate::cards::{
    book_cover_size, card_title, open_post, picture_frame_rounded, post_picture_grid,
};
use inkling_app_state::{InklingApp, picture_path};
use inkling_protocol::{ItemKind, LibraryCard};
use inkling_rune_kit::{InklingTokens, card_shell, kind_label};
use rune::{El, col, el, text};
use rune_kit::{Kit, Markdown, MissingImage};
use serde_json::Value;

/// About as wide as X draws a post.
const POST_WIDTH: f32 = 560.0;
/// The tallest a saved picture is drawn above its words.
const PICTURE_HEIGHT: f32 = 420.0;
/// How tall a post's pictures are when there are several, or their shape is not known.
const POST_PICTURES_HEIGHT: f32 = 360.0;

pub(super) fn saved_page(s: &InklingApp, card: &LibraryCard, k: &Kit) -> El {
    let shown = if ItemKind::parse_or_default(&card.kind) == ItemKind::Post {
        post(s, card, k)
    } else {
        page(s, card, k)
    };
    col()
        .key("detail-saved-page")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .items_center()
        .px(40.0)
        .pt(28.0)
        .pb(48.0)
        .child(shown)
}

/// The post on a card of its own, its pictures above its words as in the library.
fn post(s: &InklingApp, card: &LibraryCard, k: &Kit) -> El {
    let social = card.metadata.social.as_ref();
    let media = social.and_then(|social| social.get("media"));
    // One picture of a known shape is shown whole.
    let alone = media
        .and_then(Value::as_array)
        .filter(|media| media.len() == 1)
        .and_then(|media| fit(&media[0]["width"], &media[0]["height"], POST_WIDTH));
    let size = alone.unwrap_or([POST_WIDTH, POST_PICTURES_HEIGHT]);
    let pictures = post_picture_grid(card, media, &s.pictures, size, k).map(|grid| {
        col()
            .w_full()
            .items_center()
            .child(el().w(size[0]).child(grid))
    });

    let words = social
        .and_then(|social| social["text"].as_str())
        .unwrap_or_default();
    let added = added_to_post(&s.detail_body.text, words).map(|added| read_only(added, k));

    col()
        .w_full()
        .max_w(POST_WIDTH)
        .min_w(0.0)
        .gap(18.0)
        .child(
            card_shell(false, k)
                .children(pictures)
                .child(open_post(card, &s.pictures, k)),
        )
        .children(added)
}

/// The picture, where it came from, its title and what is known about it.
fn page(s: &InklingApp, card: &LibraryCard, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let width = s.settings.reader_width.max_width();
    let title = s.detail_title.text.trim();
    let title = if title.is_empty() {
        card_title(card)
    } else {
        title
    };
    let body = s.detail_body.text.trim();
    let about = card
        .description
        .as_deref()
        .map(str::trim)
        .filter(|about| !about.is_empty() && *about != title && !body.starts_with(about));

    col()
        .w_full()
        .max_w(width)
        .min_w(0.0)
        .gap(14.0)
        .children(picture(s, card, width, k))
        .child(
            text(source_line(card))
                .font(inkling_rune_kit::sized(k.ty.small, 12.5))
                .color(t.muted),
        )
        .child(
            text(title.to_owned())
                .font(inkling_rune_kit::sized(k.ty.body_medium, 26.0))
                .color(t.ink_strong)
                .wrap(),
        )
        .children(about.map(|about| {
            text(about.to_owned())
                .font(inkling_rune_kit::sized(k.ty.ui, 15.0))
                .color(t.ink_soft)
                .wrap()
        }))
        .children((!body.is_empty()).then(|| read_only(body, k)))
}

/// The kept picture, whole when its shape is known.
fn picture(s: &InklingApp, card: &LibraryCard, width: f32, k: &Kit) -> Option<El> {
    picture_path(card)?;
    let t = k.ext::<InklingTokens>();
    let cover = (ItemKind::parse_or_default(&card.kind) == ItemKind::Book)
        .then(|| book_cover_size(card, PICTURE_HEIGHT))
        .flatten();
    let side = |value: &Option<Value>| value.clone().unwrap_or_default();
    let shaped = cover.or_else(|| {
        fit(
            &side(&card.metadata.media_width),
            &side(&card.metadata.media_height),
            width,
        )
    });
    let [wide, tall] = shaped.unwrap_or([width, 320.0]);
    let placeholder = el().w_full().h(tall).radius(12.0).fill(t.hover);
    let frame = picture_frame_rounded(card, &s.pictures, tall, 12.0, None, placeholder);
    Some(match shaped {
        Some(_) => col()
            .w_full()
            .items_center()
            .child(el().w(wide).child(frame)),
        None => frame,
    })
}

/// The largest box of a picture's shape that is at most `width` wide and not too tall.
fn fit(wide: &Value, tall: &Value, width: f32) -> Option<[f32; 2]> {
    let (wide, tall) = (wide.as_u64()?, tall.as_u64()?);
    if wide == 0 || tall == 0 {
        return None;
    }
    #[allow(clippy::cast_precision_loss)]
    let shape = wide as f32 / tall as f32;
    let fitted = width.min(PICTURE_HEIGHT * shape);
    Some([fitted, fitted / shape])
}

/// Which site an item came from and what it is, such as `example.com · Article`.
fn source_line(card: &LibraryCard) -> String {
    let kind = ItemKind::parse_or_default(&card.kind);
    let extension = (kind == ItemKind::File)
        .then(|| card.local_asset_path.as_deref()?.rsplit_once('.'))
        .flatten()
        .map(|(_, extension)| format!(".{extension}"));
    [
        card.source_label.clone().filter(|label| !label.is_empty()),
        Some(kind_label(kind).to_owned()),
        extension,
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" \u{b7} ")
}

/// What someone added to a post's text. A captured post's text is its words and then what it
/// quotes and links to, which its card already shows.
fn added_to_post<'a>(body: &'a str, words: &str) -> Option<&'a str> {
    let body = body.trim();
    let words = words.trim();
    let added = match body.strip_prefix(words) {
        Some(rest) => {
            let rest = rest.trim_start();
            let shown = ["Quoting ", "Link:\n", "Poll:\n"]
                .iter()
                .any(|part| rest.starts_with(part));
            if shown { "" } else { rest }
        }
        None => body,
    };
    (!added.is_empty()).then_some(added)
}

fn read_only(markdown: &str, k: &Kit) -> El {
    let words = Markdown::new(markdown)
        .selectable(true)
        .missing_image(MissingImage::Hidden)
        .on_link_tx(|app: &mut InklingApp, url, tx| {
            if url.starts_with("http://") || url.starts_with("https://") {
                open_link(app, tx, url);
            }
        });
    el().w_full().child(words.build(k))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_added_to_a_post_is_shown_under_it() {
        assert_eq!(added_to_post("hello", "hello"), None);
        assert_eq!(added_to_post("hello\n\nQuoting @a:\nhi", "hello"), None);
        assert_eq!(added_to_post("Link:\nA page\nhttps://a.example", ""), None);
        assert_eq!(
            added_to_post("hello\n\nmy thought", "hello"),
            Some("my thought")
        );
        assert_eq!(added_to_post("rewritten", "hello"), Some("rewritten"));
    }
}
