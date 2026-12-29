//! Right-hand Inspector panel matching Inkling's Info / Similar header, Close [esc] pill,
//! quiet annotation box, `In` Pile row, and key-value `DETAILS` table.

use crate::cards::card_title;
use inkling_app_state::{InklingApp, Route};
use inkling_protocol::{ImportedFrom, ItemKind, LibraryCard, SpaceKind};
use inkling_rune_kit::{
    InklingTokens, hairline, icons, kbd_pill, kind_label, section_eyebrow, space_dot,
};
use rune::{El, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, TextArea};

/// Builds the right-hand Inspector panel showing heading, annotation, Piles, details, and similar items.
#[must_use]
pub fn inspector_view(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let active_card = match &s.route {
        Route::Item(id) => s.library.card_by_id(id),
        _ => s
            .library
            .selected_ids
            .iter()
            .next()
            .and_then(|id| s.library.card_by_id(id)),
    };

    let Some(card) = active_card else {
        return col()
            .key("inspector-empty")
            .w_full()
            .h_full()
            .padding(20.0)
            .gap(10.0)
            .child(section_eyebrow("Info", k))
            .child(
                text("Select a card or open an item to view its details, annotation, and Piles.")
                    .font(inkling_rune_kit::sized(k.ty.small, 12.5))
                    .color(t.muted)
                    .wrap(),
            );
    };

    let is_open_item = matches!(&s.route, Route::Item(id) if id == &card.id);
    let kind = ItemKind::parse_or_default(&card.kind);

    let mut panel = col()
        .key("inspector-panel")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .px(22.0)
        .pt(16.0)
        .pb(24.0)
        .gap(18.0)
        .child(inspector_top_bar(is_open_item, k))
        .child(inspector_heading(card, kind, k));
    if let Some(palette) = inspector_palette(card, kind, k) {
        panel = panel.child(palette);
    }

    if let Some(imported) = s.library.imports.get(&card.id) {
        panel = panel.child(inspector_imported_section(imported, k));
    }

    if is_open_item && kind != ItemKind::Note {
        panel = panel.child(inspector_margin_note_section(s, k));
    }

    if let Some(words) = inspector_item_text(s, card, kind, k) {
        panel = panel.child(words);
    }

    panel = panel
        .child(inspector_spaces_section(s, card, k))
        .child(inspector_details_table(card, kind, k));

    if let Some(related_section) = inspector_related_section(s, &card.id, k) {
        panel = panel.child(
            el().key("inspector-similar-wrap").w_full().child(
                col()
                    .w_full()
                    .gap(14.0)
                    .child(hairline(k))
                    .child(related_section),
            ),
        );
    }

    if is_open_item {
        panel = panel.child(
            col()
                .key("inspector-footer-wrap")
                .w_full()
                .grow(1.0)
                .justify_end()
                .gap(12.0)
                .child(hairline(k))
                .child(inspector_bottom_actions(card, k)),
        );
    }

    panel
}

/// The most of an item's text the panel lays out.
const SHOWN_TEXT_CHARS: usize = 20_000;

/// What was read from a picture or PDF, or a link's description. A note, a quote and
/// an article already have their words on the stage.
fn inspector_item_text(s: &InklingApp, card: &LibraryCard, kind: ItemKind, k: &Kit) -> Option<El> {
    let on_stage =
        matches!(kind, ItemKind::Note | ItemKind::Quote) || s.library.bodies.contains_key(&card.id);
    let words = card.info_text();
    if on_stage || words.is_empty() {
        return None;
    }
    let shown = match words.char_indices().nth(SHOWN_TEXT_CHARS) {
        Some((end, _)) => format!("{}…", &words[..end]),
        None => words.to_owned(),
    };
    Some(
        col()
            .key("inspector-item-text")
            .w_full()
            .max_h(262.0)
            .scroll(rune::ScrollSpec::default())
            .child(
                text(shown)
                    .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                    .color(k.ext::<InklingTokens>().muted)
                    .wrap()
                    .selectable(true),
            ),
    )
}

/// What a link arrived with from another app, kept apart from the person's own note.
fn inspector_imported_section(imported: &ImportedFrom, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let line = |words: String| {
        text(words)
            .font(inkling_rune_kit::sized(k.ty.small, 12.0))
            .color(t.ink_soft)
            .wrap()
    };
    let mut section = col()
        .key("inspector-imported")
        .w_full()
        .gap(8.0)
        .child(section_eyebrow("Imported", k))
        .child(line(format!("Imported from {}", imported.from)));
    if !imported.folder.is_empty() {
        section = section.child(line(format!("Folder: {}", imported.folder.join(" › "))));
    }
    if !imported.tags.is_empty() {
        section = section.child(line(format!("Tags: {}", imported.tags.join(", "))));
    }
    if let Some(note) = &imported.note {
        section = section
            .child(section_eyebrow("Imported note", k))
            .child(line(note.clone()));
    }
    section
}

fn inspector_top_bar(is_open_item: bool, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    row()
        .w_full()
        .items_center()
        .justify_between()
        .child(
            row()
                .items_center()
                .gap(16.0)
                .child(
                    text("Info")
                        .font(inkling_rune_kit::sized(k.ty.ui_medium, 13.5))
                        .color(t.ink_strong),
                )
                .child(
                    text("Similar")
                        .font(inkling_rune_kit::sized(k.ty.ui, 13.5))
                        .color(t.muted),
                ),
        )
        .child(
            row()
                .key("inspector-close-btn")
                .role("button")
                .focusable(true)
                .items_center()
                .gap(7.0)
                .px(10.0)
                .py(5.0)
                .radius(10.0)
                .border(1.0, t.accent)
                .on_press(move |app: &mut InklingApp| {
                    if is_open_item {
                        app.close_item();
                    } else {
                        app.inspector.toggle();
                    }
                })
                .child(
                    text("Close")
                        .font(inkling_rune_kit::sized(k.ty.small_medium, 12.0))
                        .color(t.ink_strong),
                )
                .child(kbd_pill("esc", k)),
        )
}

fn inspector_heading(card: &LibraryCard, kind: ItemKind, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let title = card_title(card);
    if kind == ItemKind::Quote {
        let trimmed = title.trim();
        let display = if trimmed.starts_with('“') || trimmed.starts_with('"') {
            trimmed.to_owned()
        } else {
            format!("“{trimmed}”")
        };
        let mut block = col().w_full().gap(10.0).child(
            text(display)
                .font(inkling_rune_kit::sized(k.ty.body_medium, 20.0))
                .color(t.ink_strong)
                .wrap(),
        );
        if let Some(attr) = card
            .description
            .as_deref()
            .map(str::trim)
            .filter(|a| !a.is_empty())
        {
            let line = if attr.starts_with('—') || attr.starts_with('-') {
                attr.to_owned()
            } else {
                format!("— {attr}")
            };
            block = block.child(
                text(line)
                    .font(inkling_rune_kit::sized(k.ty.small, 12.5))
                    .color(t.muted),
            );
        }
        return block;
    }

    col().w_full().gap(6.0).child(
        text(title)
            .font(inkling_rune_kit::sized(k.ty.body_medium, 21.0))
            .color(t.ink_strong)
            .wrap(),
    )
}

fn inspector_margin_note_section(s: &InklingApp, k: &Kit) -> El {
    col()
        .key("inspector-margin-note-section")
        .w_full()
        .gap(6.0)
        .child(
            TextArea::new(&s.detail_note)
                .label("Margin note")
                .placeholder("Add a note…")
                .rows(4)
                .width(None)
                .return_inserts_newline(true)
                .on_edit(|app: &mut InklingApp| {
                    app.detail_dirty = true;
                    &mut app.detail_note
                })
                .build(k)
                .key("inspector-margin-note"),
        )
        .child(
            row().w_full().justify_end().child(
                Button::new("Save")
                    .variant(ButtonVariant::Ghost)
                    .control_size(ControlSize::Regular)
                    .on_press(InklingApp::save_active_detail)
                    .build(k)
                    .key("inspector-save-note-btn"),
            ),
        )
}

fn inspector_spaces_section(s: &InklingApp, card: &LibraryCard, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let mut spaces_box = col().w_full().gap(4.0);
    for space in &s.library.spaces {
        if space.kind != SpaceKind::Regular {
            continue;
        }
        let is_member = s
            .library
            .space_members
            .get(&space.id)
            .is_some_and(|set| set.contains(&card.id));
        let toggle_space = space.id.clone();
        let toggle_card = card.id.clone();
        let row_el = row()
            .key(format!("inspector-space-{}", space.id))
            .role("checkbox")
            .checked(is_member)
            .focusable(true)
            .w_full()
            .min_h(28.0)
            .items_center()
            .justify_between()
            .px(8.0)
            .py(5.0)
            .radius(7.0)
            .on_press(move |app: &mut InklingApp| {
                app.toggle_item_space(&toggle_space, &toggle_card);
            })
            .child(
                row()
                    .items_center()
                    .gap(8.0)
                    .min_w(0.0)
                    .child(space_dot(space.color, 7.0, k))
                    .child(
                        text(space.name.clone())
                            .font(inkling_rune_kit::sized(
                                if is_member {
                                    k.ty.small_medium
                                } else {
                                    k.ty.small
                                },
                                12.5,
                            ))
                            .color(if is_member { t.ink_strong } else { t.ink_soft }),
                    ),
            )
            .child(if is_member {
                icon(&icons::CHECK, 12.0).color(t.accent_strong)
            } else {
                el().size(12.0, 12.0)
            });
        spaces_box = spaces_box.child(if is_member {
            row_el.fill(t.accent_soft)
        } else {
            row_el
        });
    }

    col()
        .key("inspector-spaces-section")
        .w_full()
        .gap(6.0)
        .child(
            text("In")
                .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                .color(t.muted),
        )
        .child(spaces_box)
}

/// The colors measured from the item's picture; a quote shows none.
fn inspector_palette(card: &LibraryCard, kind: ItemKind, k: &Kit) -> Option<El> {
    let t = k.ext::<InklingTokens>();
    let palette = card.palette.as_ref().filter(|_| kind != ItemKind::Quote)?;
    let mut shown: Vec<&str> = Vec::new();
    let mut swatches = row().key("inspector-palette").gap(6.0);
    for hex in palette {
        let Some(color) = rune::hex(hex).filter(|_| !shown.contains(&hex.as_str())) else {
            continue;
        };
        shown.push(hex);
        swatches = swatches.child(
            col()
                .w(22.0)
                .h(22.0)
                .radius(6.0)
                .fill(color)
                .border(1.0, t.border),
        );
    }
    (!shown.is_empty()).then_some(swatches)
}

fn inspector_details_table(card: &LibraryCard, kind: ItemKind, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let from = card
        .source_label
        .as_deref()
        .or(card.source_url.as_deref())
        .unwrap_or("Local library");

    let detail_row = |label: &'static str, value: String| {
        row()
            .w_full()
            .items_center()
            .justify_between()
            .gap(12.0)
            .child(
                text(label)
                    .font(inkling_rune_kit::sized(k.ty.small, 12.5))
                    .color(t.muted),
            )
            .child(
                text(value)
                    .font(inkling_rune_kit::sized(k.ty.small, 12.5))
                    .color(t.ink_soft),
            )
    };

    let mut rows = col()
        .key("inspector-details-table")
        .w_full()
        .gap(8.0)
        .child(section_eyebrow("Details", k))
        .child(detail_row("Type", kind_label(kind).to_owned()))
        .child(detail_row("From", from.to_owned()));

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
        rows = rows.child(detail_row("Size", format!("{w} × {h}")));
    }

    rows
}

fn inspector_related_section(s: &InklingApp, card_id: &str, k: &Kit) -> Option<El> {
    let t = k.ext::<InklingTokens>();
    let related = s.similar_cards(card_id, 4);
    if related.is_empty() {
        return None;
    }
    let mut related_list = col().key("inspector-similar-list").w_full().gap(2.0);
    for rel in related {
        let rel_id = rel.id.clone();
        let rel_title = card_title(rel);
        let rel_kind = ItemKind::parse_or_default(&rel.kind);
        let short_title = if rel_title.chars().count() > 36 {
            let mut truncated: String = rel_title.chars().take(35).collect();
            truncated.push('…');
            truncated
        } else {
            rel_title.to_owned()
        };
        related_list = related_list.child(
            row()
                .key(format!("inspector-similar-{rel_id}"))
                .role("button")
                .focusable(true)
                .w_full()
                .min_h(28.0)
                .items_center()
                .gap(9.0)
                .px(8.0)
                .py(5.0)
                .radius(7.0)
                .on_press(move |app: &mut InklingApp| app.open_item(rel_id.clone()))
                .child(
                    el().size(6.0, 6.0)
                        .radius(3.0)
                        .fill(t.kind.for_kind(rel_kind)),
                )
                .child(
                    text(short_title)
                        .font(inkling_rune_kit::sized(k.ty.small, 12.5))
                        .color(t.ink_soft),
                ),
        );
    }
    Some(
        col()
            .w_full()
            .gap(6.0)
            .child(section_eyebrow("Similar", k))
            .child(related_list),
    )
}

fn inspector_bottom_actions(card: &LibraryCard, k: &Kit) -> El {
    let id_for_archive = card.id.clone();
    let archived = card.archived;
    row()
        .w_full()
        .items_center()
        .justify_between()
        .pt(4.0)
        .child(
            Button::new("Save")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(InklingApp::save_active_detail)
                .build(k)
                .key("inspector-footer-save-btn"),
        )
        .child(
            Button::new(if archived { "Restore" } else { "Trash" })
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp| {
                    app.set_item_archived(&id_for_archive, !archived);
                })
                .build(k)
                .key("inspector-footer-trash-btn"),
        )
}
