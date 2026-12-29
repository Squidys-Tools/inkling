//! Editorial card renderers for all 9 Inkling item kinds plus the inline Add Tile.

mod editorial;
mod media;
mod picture;

pub use picture::picture_frame;

use inkling_protocol::{ItemKind, LibraryCard};
use inkling_rune_kit::{InklingTokens, card_shell, icons, kind_eyebrow};
use rune::{Color, DragPayload, El, col, el, icon, row, text};
use rune_kit::Kit;

use inkling_app_state::{CaptureTab, CardDrag, InklingApp, Pictures, picture_path};

/// Estimates a deterministic editorial card height (in points) for the masonry lane solver.
#[must_use]
pub fn estimate_card_height(card: &LibraryCard, lane_width: f32) -> f32 {
    let kind = ItemKind::parse_or_default(&card.kind);
    let base = match kind {
        ItemKind::Quote => 200.0,
        ItemKind::Book => 272.0,
        ItemKind::Image => {
            if let (Some(w), Some(h)) = (
                card.metadata
                    .media_width
                    .as_ref()
                    .and_then(serde_json::Value::as_u64),
                card.metadata
                    .media_height
                    .as_ref()
                    .and_then(serde_json::Value::as_u64),
            ) && w > 0
                && h > 0
            {
                #[allow(clippy::cast_precision_loss)]
                let aspect = (h as f32 / w as f32).clamp(0.65, 1.45);
                (lane_width * aspect + 54.0).clamp(180.0, 360.0)
            } else {
                240.0
            }
        }
        ItemKind::Video => 242.0,
        ItemKind::Pdf => 176.0,
        ItemKind::Note => {
            let extra = card.description.as_ref().map_or(0.0, |d| {
                f32::from(u16::try_from(d.len().min(220)).unwrap_or(220)) * 0.28
            });
            162.0 + extra
        }
        ItemKind::Article => {
            let extra = card.description.as_ref().map_or(0.0, |d| {
                f32::from(u16::try_from(d.len().min(200)).unwrap_or(200)) * 0.25
            });
            172.0 + extra
        }
        ItemKind::Post => 184.0,
        ItemKind::File => 136.0,
    };
    let banner =
        if matches!(kind, ItemKind::Image | ItemKind::Video) || picture_path(card).is_none() {
            0.0
        } else {
            BANNER_HEIGHT + 8.0
        };
    (base + banner).clamp(128.0, 520.0)
}

/// As much of a long quote as a card shows.
fn excerpt(quote: &str) -> String {
    const LIMIT: usize = 280;
    match quote.char_indices().nth(LIMIT) {
        Some((end, _)) => format!("{}…", quote[..end].trim_end()),
        None => quote.to_owned(),
    }
}

/// What a card is called. A link nobody has named yet is known by where it's from.
pub(crate) fn card_title(card: &LibraryCard) -> &str {
    card.title
        .as_deref()
        .or_else(|| card.source_url.as_ref().and(card.source_label.as_deref()))
        .unwrap_or("Untitled item")
}

/// Renders one editorial library card tailored to its [`ItemKind`].
///
/// `selected` drives the multi-select checkmark; `focused` highlights keyboard focus
/// without falsely checking the selection box. `multi_selecting` (some card is selected)
/// gives every unselected card's select control a visible ring instead of the resting hairline dot.
#[must_use]
pub fn library_card_el(
    card: &LibraryCard,
    pictures: &Pictures,
    words: Option<&str>,
    selected: bool,
    focused: bool,
    multi_selecting: bool,
    k: &Kit,
) -> El {
    let t = k.ext::<InklingTokens>();
    let id = card.id.clone();
    let title = card_title(card);
    let desc = card.description.as_deref().unwrap_or("");
    let source = card.source_label.as_deref().unwrap_or("");

    let kind = ItemKind::parse_or_default(&card.kind);
    let body = match kind {
        // A quote saved from outside this window has no title; its words are its body.
        ItemKind::Quote => {
            let quote = card.title.as_deref().or(words).unwrap_or_default();
            editorial::quote_card_body(&excerpt(quote), desc, &t, k)
        }
        ItemKind::Book => editorial::book_card_body(title, desc, source, &t, k),
        ItemKind::Note => editorial::note_card_body(title, desc, &t, k),
        ItemKind::Post => editorial::post_card_body(title, desc, source, &t, k),
        ItemKind::Article => editorial::article_card_body(title, desc, &t, k),
        ItemKind::Image => media::image_card_body(card, pictures, title, desc, source, &t, k),
        ItemKind::Video => media::video_card_body(card, pictures, title, desc, source, &t, k),
        ItemKind::Pdf => media::pdf_card_body(title, desc, &t, k),
        ItemKind::File => media::file_card_body(kind, title, desc, &t, k),
    };

    let header = row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(8.0)
        .px(16.0)
        .pt(10.0)
        .pb(6.0)
        .child(card_lead(kind, card, source, &t, k))
        .child(select_control(
            id.clone(),
            title,
            selected,
            multi_selecting,
            &t,
        ));

    let open_id = id.clone();
    let menu_id = id.clone();
    let drag_id = id.clone();
    let drag_label = if selected && multi_selecting {
        "Selected items".to_owned()
    } else {
        title.to_owned()
    };
    let trashed = card.archived;
    card_shell(selected || focused, k)
        .key(format!("card-{id}"))
        .role("button")
        .focusable(true)
        .on_press(move |s: &mut InklingApp| s.open_item(open_id.clone()))
        .on_secondary_press(move |s: &mut InklingApp, press, _| s.open_card_menu(&menu_id, press))
        .on_drag_payload(move |s: &InklingApp| {
            (!trashed).then(|| DragPayload::new(CardDrag(s.acting_ids(&drag_id))))
        })
        .drag_preview_label(drag_label)
        .child(header)
        .children(banner(card, kind, pictures))
        .child(body)
}

/// The height of the picture above the words of a saved page, post, PDF or file.
const BANNER_HEIGHT: f32 = 140.0;

/// A picture above the words, for the kinds whose body draws none itself.
fn banner(card: &LibraryCard, kind: ItemKind, pictures: &Pictures) -> Option<El> {
    if matches!(kind, ItemKind::Image | ItemKind::Video) || picture_path(card).is_none() {
        return None;
    }
    let frame = picture_frame(
        card,
        pictures,
        BANNER_HEIGHT,
        None,
        el().w_full().h(BANNER_HEIGHT),
    );
    Some(col().w_full().px(14.0).pb(8.0).child(frame))
}

/// The quiet top-left marker. Quote and Book draw nothing: the artifact already reads
/// as its kind. Article, PDF and File carry their own metadata in place of the kind name.
fn card_lead(kind: ItemKind, card: &LibraryCard, source: &str, t: &InklingTokens, k: &Kit) -> El {
    let hue = t.kind.for_kind(kind);
    match kind {
        ItemKind::Quote | ItemKind::Book => el(),
        ItemKind::Article => meta_eyebrow(hue, editorial::article_meta(card, source), false, t, k),
        ItemKind::Pdf | ItemKind::File => {
            let label = if source.is_empty() {
                if matches!(kind, ItemKind::Pdf) {
                    "PDF"
                } else {
                    "File"
                }
                .to_owned()
            } else {
                source.to_owned()
            };
            meta_eyebrow(hue, label, true, t, k)
        }
        ItemKind::Note | ItemKind::Post | ItemKind::Image | ItemKind::Video => {
            kind_eyebrow(kind, k)
        }
    }
}

fn meta_eyebrow(hue: Color, label: String, mono: bool, t: &InklingTokens, k: &Kit) -> El {
    let font = if mono {
        inkling_rune_kit::sized(k.ty.mono, 10.5)
    } else {
        inkling_rune_kit::sized(k.ty.small_medium, 10.5)
    };
    row()
        .items_center()
        .gap(6.0)
        .min_w(0.0)
        .child(el().size(5.5, 5.5).radius(2.75).fill(hue))
        .child(text(label).font(font).color(t.muted))
}

/// Select control with a fixed 24×24 hit target: a hairline dot at rest, a ring while
/// multi-selecting, and a filled copper check once selected.
fn select_control(
    id: String,
    title: &str,
    selected: bool,
    multi_selecting: bool,
    t: &InklingTokens,
) -> El {
    let mark = if selected {
        row()
            .size(20.0, 20.0)
            .radius(999.0)
            .center()
            .fill(t.accent)
            .child(icon(&icons::CHECK, 11.0).color(t.on_accent))
    } else if multi_selecting {
        el().size(16.0, 16.0)
            .radius(999.0)
            .border(1.5, t.border_strong)
    } else {
        el().size(10.0, 10.0).radius(999.0).border(1.0, t.border)
    };
    row()
        .key(format!("card-select-{id}"))
        .role("checkbox")
        .label(format!("Select {title}"))
        .checked(selected)
        .focusable(true)
        .size(24.0, 24.0)
        .radius(12.0)
        .center()
        .on_press(move |s: &mut InklingApp| s.toggle_select(&id))
        .child(mark)
}

/// Inline "Capture something" tile placed at the start of the grid.
#[must_use]
pub fn add_tile_el(k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    col()
        .key("library-add-tile")
        .role("button")
        .focusable(true)
        .w_full()
        .h(148.0)
        .radius(14.0)
        .center()
        .gap(8.0)
        .border(1.0, t.border)
        .on_press(|s: &mut InklingApp| s.open_capture(CaptureTab::Note))
        .child(
            row()
                .size(32.0, 32.0)
                .radius(999.0)
                .center()
                .fill(t.accent_soft)
                .child(icon(&icons::PLUS, 15.0).color(t.accent_strong)),
        )
        .child(
            el().pt(2.0).child(
                text("Capture something")
                    .font(inkling_rune_kit::sized(k.ty.ui_medium, 13.5))
                    .color(t.ink_strong),
            ),
        )
        .child(
            text("Note, quote, URL, or bookmarks")
                .font(inkling_rune_kit::sized(k.ty.small, 11.5))
                .color(t.muted),
        )
}
