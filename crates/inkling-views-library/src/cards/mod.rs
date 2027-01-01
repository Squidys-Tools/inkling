//! Editorial card renderers for all 9 Inkling item kinds plus the quiet inline Add Tile.

mod date;
mod editorial;
mod media;
mod picture;

pub(crate) use picture::{CARD_WIDTH, book_cover_size, post_picture_grid};
pub use picture::{picture_frame, picture_frame_rounded};

use inkling_protocol::{ItemKind, LibraryCard};
use inkling_rune_kit::{InklingTokens, card_shell, icons};
use picture::has_post_pictures;
use rune::{DragPayload, El, Key, Mods, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextArea};
use serde_json::Value;

use inkling_app_state::{CardDrag, InklingApp, Pictures, picture_path};

/// A post as its open item shows it, with everything it says.
pub(crate) fn open_post(card: &LibraryCard, pictures: &Pictures, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    editorial::post_card_body(card, pictures, true, &t, k)
}

/// Estimates a deterministic editorial card height (in points) for the masonry lane solver.
#[must_use]
pub fn estimate_card_height(card: &LibraryCard, lane_width: f32) -> f32 {
    let kind = ItemKind::parse_or_default(&card.kind);
    let base = match kind {
        ItemKind::Quote => 210.0,
        ItemKind::Book => 260.0,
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
                (lane_width * aspect).clamp(150.0, 320.0)
            } else {
                210.0
            }
        }
        ItemKind::Video => 190.0,
        ItemKind::Pdf => 200.0,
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
            174.0 + extra
        }
        ItemKind::Post => {
            let social = card.metadata.social.as_ref();
            let quote = social.and_then(|s| s.get("quote")).map_or(0.0, |quote| {
                let pictured = has_post_pictures(card, quote.get("media"));
                90.0 + if pictured { QUOTE_PICTURE_HEIGHT } else { 0.0 }
            });
            let choices = editorial::poll_choices(social).map_or(0, |choices| choices.len().min(4));
            let reply = social.and_then(|s| s.get("replyTo")).map_or(0.0, |_| 20.0);
            let link = social.and_then(|s| s.get("linkCard")).map_or(0.0, |link| {
                if link["large"] == true && link.get("imagePath").is_some() {
                    70.0 + LINK_PICTURE_HEIGHT
                } else {
                    90.0
                }
            });
            176.0 + quote + reply + link + 30.0 * f32::from(u8::try_from(choices).unwrap_or(4))
        }
        ItemKind::File => 172.0,
    };
    let drawn_above = picture_path(card).is_some()
        || (kind == ItemKind::Post && has_post_pictures(card, post_media(card)));
    let banner = if draws_its_picture(kind) || !drawn_above {
        0.0
    } else {
        BANNER_HEIGHT
    };
    (base + banner).clamp(132.0, 500.0) + date::DATE_LINE_HEIGHT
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

/// Renders one pure artifact card tailored to its [`ItemKind`].
///
/// Resting cards show zero chrome; the selection badge appears only while `selected` or
/// `multi_selecting` is active.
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
        ItemKind::Quote => {
            let quote = card.title.as_deref().or(words).unwrap_or_default();
            editorial::quote_card_body(&excerpt(quote), desc, &t, k)
        }
        ItemKind::Book => editorial::book_card_body(card, pictures, title, &t, k),
        ItemKind::Note => editorial::note_card_body(title, desc, words, &t, k),
        ItemKind::Post => editorial::post_card_body(card, pictures, false, &t, k),
        ItemKind::Article => editorial::article_card_body(card, title, desc, source, &t, k),
        ItemKind::Image => media::image_card_body(card, pictures, title, source, &t, k),
        ItemKind::Video => media::video_card_body(card, pictures, title, desc, source, &t, k),
        ItemKind::Pdf => media::pdf_card_body(card, title, desc, source, &t, k),
        ItemKind::File => media::file_card_body(title, desc, source, &t, k),
    };

    let open_id = id.clone();
    let menu_id = id.clone();
    let drag_id = id.clone();
    let drag_out_id = id.clone();
    let pick_id = id.clone();
    let through_id = id.clone();
    let preview_id = id.clone();
    let drag_label = if selected && multi_selecting {
        "Selected items".to_owned()
    } else {
        title.to_owned()
    };
    let trashed = card.archived;
    let shell = card_shell(selected || focused, k)
        .key(format!("card-{id}"))
        .role("button")
        .label(title.to_owned())
        .focusable(true)
        .on_press(move |s: &mut InklingApp| s.open_item(open_id.clone()))
        // Space looks at a card rather than pressing it. The preview's own keys take over.
        .on_key(move |s: &mut InklingApp, ev, tx| {
            let space = matches!(&ev.key, Key::Text(ch) if ch == " ");
            if !space || ev.mods != Mods::default() || s.modal.is_some() {
                return false;
            }
            s.open_quick_preview(&preview_id);
            tx.blur();
            true
        })
        .on_press_with(Mods::CMD, move |s: &mut InklingApp| {
            s.toggle_select(&pick_id);
        })
        .on_press_with(Mods::SHIFT, move |s: &mut InklingApp| {
            s.select_through(&through_id);
        })
        .on_secondary_press(move |s: &mut InklingApp, press, _| s.open_card_menu(&menu_id, press))
        .on_drag_payload(move |s: &InklingApp| {
            (!trashed).then(|| DragPayload::new(CardDrag(s.acting_ids(&drag_id))))
        })
        // Inside the window the card goes to a Pile; past its edge, to another app.
        .drag_out(move |s: &InklingApp| (!trashed).then(|| s.drag_out_item(&drag_out_id)).flatten())
        .drag_preview_label(drag_label);

    // The circle that picks a card shows while the card is hovered or focused, and stays
    // while anything is picked.
    let kept = selected || multi_selecting;
    let mut pick = select_control(id, title, selected, &t).absolute(8.0, 8.0);
    pick = if kept {
        pick.focusable(true)
    } else {
        pick.group_opacity(0.0, 1.0)
    };

    shell
        .hover_group()
        .children(banner(card, kind, pictures, k))
        .child(body)
        .child(date::date_line(card, k))
        .child(pick)
}

/// The kinds whose body draws the picture, so no banner goes above it.
const fn draws_its_picture(kind: ItemKind) -> bool {
    matches!(kind, ItemKind::Image | ItemKind::Video | ItemKind::Book)
}

/// The pictures a post keeps of its own.
fn post_media(card: &LibraryCard) -> Option<&Value> {
    card.metadata.social.as_ref()?.get("media")
}

/// The height of a link preview's picture when it spans the preview.
const LINK_PICTURE_HEIGHT: f32 = 120.0;

/// The height of the pictures of a quoted post.
const QUOTE_PICTURE_HEIGHT: f32 = 90.0;

/// The height of the picture above the words of a saved page, post, PDF or file.
const BANNER_HEIGHT: f32 = 140.0;

/// A picture above the words, for the kinds whose body draws none itself.
fn banner(card: &LibraryCard, kind: ItemKind, pictures: &Pictures, k: &Kit) -> Option<El> {
    if kind == ItemKind::Post
        && let Some(grid) = post_picture_grid(
            card,
            post_media(card),
            pictures,
            [CARD_WIDTH, BANNER_HEIGHT],
            k,
        )
    {
        return Some(grid);
    }
    if draws_its_picture(kind) || picture_path(card).is_none() {
        return None;
    }
    let frame = picture_frame_rounded(
        card,
        pictures,
        BANNER_HEIGHT,
        0.0,
        None,
        el().w_full().h(BANNER_HEIGHT),
    );
    Some(frame)
}

fn select_control(id: String, title: &str, selected: bool, t: &InklingTokens) -> El {
    let mark = if selected {
        row()
            .size(20.0, 20.0)
            .radius(999.0)
            .center()
            .fill(t.accent)
            .child(icon(&icons::CHECK, 11.0).color(t.on_accent))
    } else {
        el().size(16.0, 16.0)
            .radius(999.0)
            .border(1.5, t.border_strong)
    };
    row()
        .key(format!("card-select-{id}"))
        .role("checkbox")
        .label(format!("Select {title}"))
        .checked(selected)
        .size(24.0, 24.0)
        .radius(12.0)
        .center()
        .on_press(move |s: &mut InklingApp| s.toggle_select(&id))
        .child(mark)
}

/// The first cell of the grid: type a note or paste a link, and Enter saves it.
#[must_use]
pub fn add_tile_el(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let hint = if s.add_tile.text.trim().is_empty() {
        "Or drop files anywhere"
    } else {
        "Enter saves · Shift+Enter new line"
    };
    col()
        .key("library-add-tile")
        .w_full()
        .min_h(132.0)
        .radius(16.0)
        .px(8.0)
        .py(8.0)
        .gap(8.0)
        .justify_between()
        .fill(t.app)
        .border(1.0, t.border)
        .child(
            TextArea::new(&s.add_tile)
                .label("Add a note or a link")
                .placeholder("Type a note, or paste a link…")
                .plain()
                .auto_grow(2, 10)
                .width(None)
                .on_edit(|app: &mut InklingApp| &mut app.add_tile)
                // The tile stays ready for the next one.
                .on_submit(|app: &mut InklingApp, tx: &mut Tx| {
                    app.submit_add_tile();
                    tx.focus("add-tile-input", false);
                })
                // A pasted picture or file is saved as itself; words go into the field.
                .on_input_paste(|app: &mut InklingApp, content, _| {
                    let carried = !content.files().is_empty()
                        || (content.image().is_some() && content.text().trim().is_empty());
                    if carried {
                        app.paste(content);
                    }
                    carried
                })
                .on_key_preview(|_: &mut InklingApp, ev, tx| {
                    if ev.key != Key::Escape {
                        return false;
                    }
                    tx.blur();
                    true
                })
                .build(k)
                .key("add-tile-input"),
        )
        .child(
            el().px(8.0).pb(4.0).child(
                text(hint)
                    .font(inkling_rune_kit::sized(k.ty.mono, 11.0))
                    .color(t.faint),
            ),
        )
}
