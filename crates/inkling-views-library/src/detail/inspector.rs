//! Right-hand Inspector drawer showing metadata, live editable Margin Note, and Spaces.

use inkling_app_state::{InklingApp, Route};
use inkling_protocol::{ItemKind, SpaceKind};
use inkling_rune_kit::{InklingTokens, hairline, icons, kind_badge, section_eyebrow, space_dot};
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

    let mut spaces_box = col().w_full().gap(6.0);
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
        spaces_box = spaces_box.child(
            row()
                .key(format!("inspector-space-{space_id}"))
                .role("checkbox")
                .checked(is_member)
                .focusable(true)
                .w_full()
                .items_center()
                .justify_between()
                .px(10.0)
                .py(7.0)
                .radius(8.0)
                .fill(if is_member { t.accent_soft } else { t.sunken })
                .border(1.0, if is_member { t.accent } else { t.border })
                .on_press(move |app: &mut InklingApp| {
                    app.toggle_item_space(&toggle_space, &toggle_card);
                })
                .child(
                    row()
                        .items_center()
                        .gap(8.0)
                        .child(space_dot(space.color, 8.0, k))
                        .child(
                            text(space.name.clone())
                                .font(inkling_rune_kit::sized(k.ty.small_medium, 12.0))
                                .color(t.ink),
                        ),
                )
                .child(if is_member {
                    icon(&icons::CHECK, 12.0).color(t.accent_strong)
                } else {
                    el().size(12.0, 12.0)
                }),
        );
    }

    let meta_row = |label: &'static str, value: String| {
        col()
            .gap(2.0)
            .child(
                text(label)
                    .font(inkling_rune_kit::sized(k.ty.small, 11.0))
                    .color(t.faint),
            )
            .child(
                text(value)
                    .font(inkling_rune_kit::sized(k.ty.ui, 12.5))
                    .color(t.ink_soft)
                    .wrap(),
            )
    };

    let is_open_item = matches!(&s.route, Route::Item(id) if id == &card.id);
    let mut panel = col()
        .key("inspector-panel")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .padding(18.0)
        .gap(14.0)
        .child(section_eyebrow("Inspector", k))
        .child(row().child(kind_badge(ItemKind::parse_or_default(&card.kind), k)))
        .child(meta_row(
            "Title",
            card.title
                .clone()
                .unwrap_or_else(|| "Untitled item".to_owned()),
        ))
        .child(meta_row(
            "Source",
            card.source_label
                .clone()
                .or_else(|| card.source_url.clone())
                .unwrap_or_else(|| "Local library".to_owned()),
        ));

    if is_open_item {
        panel = panel.child(
            col()
                .key("inspector-margin-note-section")
                .w_full()
                .gap(8.0)
                .child(hairline(k))
                .child(section_eyebrow("Margin Note", k))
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
        );
    }

    panel
        .child(hairline(k))
        .child(section_eyebrow("Spaces", k))
        .child(spaces_box)
}
