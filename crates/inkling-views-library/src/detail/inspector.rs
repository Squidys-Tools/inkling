//! Right-hand Inspector drawer showing metadata, live editable Margin Note, and Spaces.

use inkling_app_state::{InklingApp, Route};
use inkling_protocol::{ItemKind, SpaceKind};
use inkling_rune_kit::{InklingTokens, hairline, icons, kind_eyebrow, section_eyebrow, space_dot};
use rune::{El, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, TextArea};

/// Builds the right-hand Inspector drawer showing item metadata, margin notes, and Space memberships.
#[must_use]
#[allow(clippy::too_many_lines)]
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
                text(
                    "Select a card or open an item to view its metadata, margin note, and Spaces.",
                )
                .font(inkling_rune_kit::sized(k.ty.small, 12.5))
                .color(t.muted)
                .wrap(),
            );
    };

    let mut spaces_box = col().w_full().gap(2.0);
    for space in &s.library.spaces {
        if space.kind != SpaceKind::Regular {
            continue;
        }
        let space_id = space.id.clone();
        let card_id = card.id.clone();
        let is_member = s
            .library
            .space_members
            .get(&space_id)
            .is_some_and(|set| set.contains(&card_id));
        let toggle_space = space_id.clone();
        let toggle_card = card_id.clone();
        let name_style = if is_member {
            k.ty.small_medium
        } else {
            k.ty.small
        };
        let space_row = row()
            .key(format!("inspector-space-{space_id}"))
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

    let title = card
        .title
        .clone()
        .unwrap_or_else(|| "Untitled item".to_owned());
    let source = card
        .source_label
        .clone()
        .or_else(|| card.source_url.clone())
        .unwrap_or_else(|| "Local library".to_owned());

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

    if is_open_item {
        panel = panel.child(hairline(k)).child(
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
                ),
        );
    }

    let mut panel = panel.child(hairline(k)).child(
        col()
            .w_full()
            .gap(8.0)
            .child(section_eyebrow("Spaces", k))
            .child(spaces_box),
    );

    let related = s.similar_cards(&card.id, 4);
    if !related.is_empty() {
        let mut related_list = col().key("inspector-similar-list").w_full().gap(4.0);
        for rel in related {
            let rel_id = rel.id.clone();
            let rel_title = rel
                .title
                .clone()
                .unwrap_or_else(|| "Untitled item".to_owned());
            let rel_kind = ItemKind::parse_or_default(&rel.kind).as_str().to_owned();
            let short_title = if rel_title.chars().count() > 38 {
                let mut truncated: String = rel_title.chars().take(37).collect();
                truncated.push('…');
                truncated
            } else {
                rel_title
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
        panel = panel.child(hairline(k)).child(
            col()
                .w_full()
                .gap(8.0)
                .child(section_eyebrow("Related", k))
                .child(related_list),
        );
    }

    panel
}
