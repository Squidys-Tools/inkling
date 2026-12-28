//! Item Detail, Editorial Markdown Reader, Focus Note Editor, and Metadata/Spaces Inspector.

use inkling_protocol::{ItemKind, SpaceKind};
use inkling_rune_kit::{InklingTokens, hairline, icons, kind_badge, section_eyebrow, space_dot};
use rune::{El, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, Markdown, TextArea, TextInput};

use inkling_app_state::{InklingApp, ReaderWidth, Route};

/// Renders the dedicated Item Detail + Reader + Focus Note Editor workspace.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn item_detail_view(s: &InklingApp, item_id: &str, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let Some(card) = s.library.card_by_id(item_id) else {
        return col()
            .w_full()
            .h_full()
            .center()
            .gap(12.0)
            .child(
                text("That item is no longer in your library.")
                    .font(inkling_rune_kit::sized(k.ty.body_medium, 17.0))
                    .color(t.ink_strong),
            )
            .child(
                Button::new("Back to library")
                    .variant(ButtonVariant::Neutral)
                    .on_press(InklingApp::close_item)
                    .build(k)
                    .key("detail-missing-back"),
            );
    };

    let id_for_archive = card.id.clone();
    let archived = card.archived;
    let has_article = card.has_article_content || s.library.articles.contains_key(&card.id);

    let header = row()
        .key("detail-header")
        .w_full()
        .items_center()
        .justify_between()
        .px(24.0)
        .py(12.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(
            row()
                .items_center()
                .gap(10.0)
                .child(
                    Button::new("Back")
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Small)
                        .on_press(InklingApp::close_item)
                        .build(k)
                        .key("detail-back-btn"),
                )
                .child(kind_badge(ItemKind::parse_or_default(&card.kind), k)),
        )
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(if has_article {
                    Button::new(if s.reader_mode {
                        "Edit notes"
                    } else {
                        "Reader view"
                    })
                    .variant(ButtonVariant::Neutral)
                    .control_size(ControlSize::Small)
                    .on_press(|app: &mut InklingApp| app.reader_mode = !app.reader_mode)
                    .build(k)
                    .key("detail-reader-toggle")
                } else {
                    el().size(0.0, 0.0)
                })
                .child(
                    Button::new("Save")
                        .variant(ButtonVariant::Submit)
                        .control_size(ControlSize::Small)
                        .on_press(InklingApp::save_active_detail)
                        .build(k)
                        .key("detail-save-btn"),
                )
                .child(
                    Button::new(if archived { "Restore" } else { "Trash" })
                        .variant(if archived {
                            ButtonVariant::Neutral
                        } else {
                            ButtonVariant::Danger
                        })
                        .control_size(ControlSize::Small)
                        .on_press(move |app: &mut InklingApp| {
                            app.set_item_archived(&id_for_archive, !archived);
                        })
                        .build(k)
                        .key("detail-archive-btn"),
                ),
        );

    let main_body = if s.reader_mode && has_article {
        let md = s
            .library
            .articles
            .get(&card.id)
            .cloned()
            .unwrap_or_else(|| s.detail_body.text.clone());
        let width_controls = row()
            .items_center()
            .gap(6.0)
            .child(section_eyebrow("Measure", k))
            .child(reader_width_chip(
                ReaderWidth::Narrow,
                s.settings.reader_width,
                k,
            ))
            .child(reader_width_chip(
                ReaderWidth::Comfortable,
                s.settings.reader_width,
                k,
            ))
            .child(reader_width_chip(
                ReaderWidth::Wide,
                s.settings.reader_width,
                k,
            ));

        col()
            .key("detail-reader-scroll")
            .grow(1.0)
            .min_h(0.0)
            .h_full()
            .scroll(rune::ScrollSpec::default())
            .items_center()
            .padding(32.0)
            .child(
                col()
                    .w(s.settings.reader_width.max_width())
                    .gap(18.0)
                    .child(width_controls)
                    .child(hairline(k))
                    .child(Markdown::new(md).selectable(true).build(k)),
            )
    } else {
        let word_count = s.detail_body.text.split_whitespace().count();
        col()
            .key("detail-editor-scroll")
            .grow(1.0)
            .min_h(0.0)
            .h_full()
            .scroll(rune::ScrollSpec::default())
            .items_center()
            .padding(32.0)
            .child(
                col()
                    .w(680.0)
                    .gap(16.0)
                    .child(
                        TextInput::new(&s.detail_title)
                            .label("Item title")
                            .placeholder("Untitled")
                            .large()
                            .width(Some(680.0))
                            .on_edit(|app: &mut InklingApp| {
                                app.detail_dirty = true;
                                &mut app.detail_title
                            })
                            .build(k)
                            .key("detail-title-input"),
                    )
                    .child(
                        if ItemKind::parse_or_default(&card.kind) == ItemKind::Quote {
                            row()
                                .w_full()
                                .padding(14.0)
                                .radius(10.0)
                                .fill(t.surface)
                                .border(1.0, t.card.quote_rule)
                                .child(
                                    text(
                                        card.description
                                            .clone()
                                            .unwrap_or_else(|| "Attribution".to_owned()),
                                    )
                                    .font(inkling_rune_kit::sized(k.ty.ui, 13.0))
                                    .color(t.card.quote_kicker),
                                )
                        } else {
                            el().size(0.0, 0.0)
                        },
                    )
                    .child(
                        TextArea::new(&s.detail_body)
                            .label("Item content")
                            .placeholder("Write thoughts, excerpts, or markdown notes…")
                            .rows(14)
                            .width(Some(680.0))
                            .return_inserts_newline(true)
                            .on_edit(|app: &mut InklingApp| {
                                app.detail_dirty = true;
                                &mut app.detail_body
                            })
                            .build(k)
                            .key("detail-body-editor"),
                    )
                    .child(
                        row()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                text(format!("{word_count} words"))
                                    .font(inkling_rune_kit::sized(k.ty.mono, 11.5))
                                    .color(t.muted),
                            )
                            .child(
                                text(if s.detail_dirty {
                                    "Unsaved edits"
                                } else {
                                    "All changes saved"
                                })
                                .font(inkling_rune_kit::sized(k.ty.small, 11.5))
                                .color(if s.detail_dirty {
                                    t.accent_strong
                                } else {
                                    t.faint
                                }),
                            ),
                    ),
            )
    };

    col()
        .key("detail-root")
        .w_full()
        .h_full()
        .child(header)
        .child(main_body)
}

/// Builds the right-hand Inspector drawer showing item metadata and Space memberships.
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
                    "Select a card or open an item to view its metadata, source link, and Spaces.",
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
                .label(format!("Assign to Space {}", space.name))
                .checked(is_member)
                .focusable(true)
                .w_full()
                .items_center()
                .justify_between()
                .px(10.0)
                .py(6.0)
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

    col()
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
        ))
        .child(hairline(k))
        .child(section_eyebrow("Spaces", k))
        .child(spaces_box)
}

fn reader_width_chip(option: ReaderWidth, current: ReaderWidth, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let active = option == current;
    row()
        .key(format!("reader-width-{option:?}"))
        .role("button")
        .label(format!("Reader width {}", option.label()))
        .focusable(true)
        .px(9.0)
        .py(4.0)
        .radius(999.0)
        .fill(if active { t.accent_soft } else { t.sunken })
        .border(1.0, if active { t.accent } else { t.border })
        .on_press(move |app: &mut InklingApp| app.settings.reader_width = option)
        .child(
            text(option.label())
                .font(inkling_rune_kit::sized(k.ty.small_medium, 11.0))
                .color(if active { t.accent_strong } else { t.muted }),
        )
}
