//! Right-hand Inspector drawer showing metadata, live editable Margin Note, and Spaces.

use crate::cards::card_title;
use inkling_app_state::{InklingApp, Route};
use inkling_protocol::{ImportedFrom, ItemKind, SpaceKind};
use inkling_rune_kit::{InklingTokens, hairline, icons, kind_eyebrow, section_eyebrow, space_dot};
use rune::{El, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, TextArea};

/// Builds the right-hand Inspector drawer showing item metadata, margin notes, and Space memberships.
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
            .padding(18.0)
            .gap(10.0)
            .child(section_eyebrow("Inspector", k))
            .child(
                text("Select a card or open an item to view its metadata, margin note, and Piles.")
                    .font(inkling_rune_kit::sized(k.ty.small, 12.5))
                    .color(t.muted)
                    .wrap(),
            );
    };

    let title = card_title(card);
    let source = card
        .source_label
        .as_deref()
        .or(card.source_url.as_deref())
        .unwrap_or("Local library");

    let is_open_item = matches!(&s.route, Route::Item(id) if id == &card.id);
    let mut panel = col()
        .key("inspector-panel")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .px(18.0)
        .pt(18.0)
        .pb(24.0)
        .gap(16.0)
        .child(section_eyebrow("Inspector", k))
        .child(
            col()
                .w_full()
                .gap(8.0)
                .child(kind_eyebrow(ItemKind::parse_or_default(&card.kind), k))
                .child(
                    text(title)
                        .font(inkling_rune_kit::sized(k.ty.body_medium, 15.0))
                        .color(t.ink_strong)
                        .wrap(),
                )
                .child(
                    text(source)
                        .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                        .color(t.muted)
                        .wrap(),
                ),
        );

    if let Some(imported) = s.library.imports.get(&card.id) {
        panel = panel
            .child(hairline(k))
            .child(inspector_imported_section(imported, k));
    }

    if is_open_item {
        panel = panel
            .child(hairline(k))
            .child(inspector_margin_note_section(s, k));
    }

    panel = panel.child(hairline(k)).child(
        col()
            .w_full()
            .gap(8.0)
            .child(section_eyebrow("Piles", k))
            .child(inspector_spaces_section(s, card, k)),
    );

    if let Some(related_section) = inspector_related_section(s, &card.id, k) {
        panel = panel.child(hairline(k)).child(related_section);
    }

    panel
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

fn inspector_spaces_section(s: &InklingApp, card: &inkling_protocol::LibraryCard, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let mut spaces_box = col().w_full().gap(2.0);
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
        let name_style = if is_member {
            k.ty.small_medium
        } else {
            k.ty.small
        };
        let space_row = row()
            .key(format!("inspector-space-{}", space.id))
            .role("checkbox")
            .checked(is_member)
            .focusable(true)
            .w_full()
            .min_h(30.0)
            .items_center()
            .justify_between()
            .px(10.0)
            .py(6.0)
            .radius(7.0)
            .on_press(move |app: &mut InklingApp| {
                app.toggle_item_space(&toggle_space, &toggle_card);
            })
            .child(
                row()
                    .items_center()
                    .gap(9.0)
                    .min_w(0.0)
                    .child(space_dot(space.color, 7.0, k))
                    .child(
                        text(space.name.clone())
                            .font(inkling_rune_kit::sized(name_style, 12.5))
                            .color(if is_member { t.ink_strong } else { t.ink_soft }),
                    ),
            )
            .child(if is_member {
                icon(&icons::CHECK, 12.0).color(t.accent_strong)
            } else {
                el().size(12.0, 12.0)
            });
        spaces_box = spaces_box.child(if is_member {
            space_row.fill(t.accent_soft)
        } else {
            space_row
        });
    }
    spaces_box
}

fn inspector_margin_note_section(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    col()
        .key("inspector-margin-note-section")
        .w_full()
        .gap(10.0)
        .child(section_eyebrow("Margin Note", k))
        .child(
            col()
                .w_full()
                .gap(10.0)
                .padding(10.0)
                .radius(10.0)
                .fill(t.card.paper)
                .border(1.0, t.card.paper_edge)
                .child(
                    TextArea::new(&s.detail_note)
                        .label("Margin note")
                        .placeholder("Add a personal annotation…")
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
                        Button::new("Save note")
                            .variant(ButtonVariant::Neutral)
                            .control_size(ControlSize::Regular)
                            .on_press(InklingApp::save_active_detail)
                            .build(k)
                            .key("inspector-save-note-btn"),
                    ),
                ),
        )
}

fn inspector_related_section(s: &InklingApp, card_id: &str, k: &Kit) -> Option<El> {
    let t = k.ext::<InklingTokens>();
    let related = s.similar_cards(card_id, 4);
    if related.is_empty() {
        return None;
    }
    let mut related_list = col().key("inspector-similar-list").w_full().gap(4.0);
    for rel in related {
        let rel_id = rel.id.clone();
        let rel_title = card_title(rel);
        let rel_kind = ItemKind::parse_or_default(&rel.kind).as_str();
        let short_title = if rel_title.chars().count() > 38 {
            let mut truncated: String = rel_title.chars().take(37).collect();
            truncated.push('…');
            truncated
        } else {
            rel_title.to_owned()
        };
        related_list = related_list.child(
            col()
                .key(format!("inspector-similar-{rel_id}"))
                .role("button")
                .focusable(true)
                .w_full()
                .min_h(36.0)
                .gap(2.0)
                .px(10.0)
                .py(7.0)
                .radius(8.0)
                .fill(t.sunken)
                .border(1.0, t.border)
                .on_press(move |app: &mut InklingApp| app.open_item(rel_id.clone()))
                .child(
                    text(short_title)
                        .font(inkling_rune_kit::sized(k.ty.small_medium, 12.0))
                        .color(t.ink_strong)
                        .wrap(),
                )
                .child(
                    text(rel_kind)
                        .font(inkling_rune_kit::sized(k.ty.mono, 10.0))
                        .color(t.faint),
                ),
        );
    }
    Some(
        col()
            .w_full()
            .gap(8.0)
            .child(section_eyebrow("Related", k))
            .child(related_list),
    )
}
