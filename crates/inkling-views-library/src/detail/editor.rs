//! Item Detail view with Editorial Markdown Reader and Focus Note Editor (`Cmd+S` to save).

use inkling_app_state::{InklingApp, ReaderWidth};
use inkling_protocol::ItemKind;
use inkling_rune_kit::{InklingTokens, hairline, kind_eyebrow, section_eyebrow};
use rune::{El, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, Markdown, TextArea, TextInput};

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
    let id_for_delete = card.id.clone();
    let archived = card.archived;
    let has_article = card.has_article_content || s.library.articles.contains_key(&card.id);
    let (prev_id, next_id) = s.adjacent_item_ids(&card.id);

    let prev_btn = prev_id.map_or_else(
        || el().size(0.0, 0.0),
        |pid| {
            Button::new("Prev")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp| app.open_item(pid.clone()))
                .build(k)
                .key("detail-prev-btn")
        },
    );

    let next_btn = next_id.map_or_else(
        || el().size(0.0, 0.0),
        |nid| {
            Button::new("Next")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp| app.open_item(nid.clone()))
                .build(k)
                .key("detail-next-btn")
        },
    );

    let header = row()
        .key("detail-header")
        .w_full()
        .items_center()
        .justify_between()
        .px(20.0)
        .py(10.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(
            row()
                .items_center()
                .gap(10.0)
                .child(
                    Button::new("Back")
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Regular)
                        .on_press(InklingApp::close_item)
                        .build(k)
                        .key("detail-back-btn"),
                )
                .child(prev_btn)
                .child(next_btn)
                .child(el().w(1.0).h(14.0).fill(t.border))
                .child(kind_eyebrow(ItemKind::parse_or_default(&card.kind), k)),
        )
        .child(
            row()
                .items_center()
                .gap(6.0)
                .child(if has_article {
                    Button::new(if s.reader_mode {
                        "Edit notes"
                    } else {
                        "Reader view"
                    })
                    .variant(ButtonVariant::Ghost)
                    .control_size(ControlSize::Regular)
                    .on_press(|app: &mut InklingApp| app.reader_mode = !app.reader_mode)
                    .build(k)
                    .key("detail-reader-toggle")
                } else {
                    el().size(0.0, 0.0)
                })
                .child(
                    Button::new("Save")
                        .variant(ButtonVariant::Submit)
                        .control_size(ControlSize::Regular)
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
                        .control_size(ControlSize::Regular)
                        .on_press(move |app: &mut InklingApp| {
                            app.set_item_archived(&id_for_archive, !archived);
                        })
                        .build(k)
                        .key("detail-archive-btn"),
                )
                .child(if archived {
                    Button::new("Delete forever")
                        .variant(ButtonVariant::Danger)
                        .control_size(ControlSize::Regular)
                        .on_press(move |app: &mut InklingApp| {
                            app.delete_item_permanently(&id_for_delete);
                        })
                        .build(k)
                        .key("detail-delete-forever-btn")
                } else {
                    el().size(0.0, 0.0)
                }),
        );

    let main_body = if s.reader_mode && has_article {
        let md = s
            .library
            .articles
            .get(&card.id)
            .cloned()
            .unwrap_or_else(|| s.detail_body.text.clone());
        let current = s.settings.reader_width;
        let width_controls = row()
            .w_full()
            .items_center()
            .justify_between()
            .child(section_eyebrow("Measure", k))
            .child(
                row()
                    .items_center()
                    .gap(2.0)
                    .padding(2.0)
                    .radius(8.0)
                    .fill(t.sunken)
                    .border(1.0, t.border)
                    .child(reader_width_segment(ReaderWidth::Narrow, current, k))
                    .child(reader_width_segment(ReaderWidth::Comfortable, current, k))
                    .child(reader_width_segment(ReaderWidth::Wide, current, k)),
            );

        col()
            .key("detail-reader-scroll")
            .grow(1.0)
            .min_h(0.0)
            .h_full()
            .scroll(rune::ScrollSpec::default())
            .items_center()
            .px(40.0)
            .pt(28.0)
            .pb(56.0)
            .child(
                col()
                    .w(current.max_width())
                    .gap(20.0)
                    .child(width_controls)
                    .child(hairline(k))
                    .child(Markdown::new(md).selectable(true).build(k)),
            )
    } else {
        let word_count = s.detail_body.text.split_whitespace().count();
        let word_label = if word_count == 1 { "word" } else { "words" };
        col()
            .key("detail-editor-scroll")
            .grow(1.0)
            .min_h(0.0)
            .h_full()
            .scroll(rune::ScrollSpec::default())
            .items_center()
            .px(40.0)
            .pt(40.0)
            .pb(56.0)
            .child(
                col()
                    .w(680.0)
                    .gap(20.0)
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
                                .px(14.0)
                                .py(6.0)
                                .border_sides([0.0, 0.0, 0.0, 2.0], t.card.quote_rule)
                                .child(
                                    text(
                                        card.description
                                            .clone()
                                            .unwrap_or_else(|| "Attribution".to_owned()),
                                    )
                                    .font(inkling_rune_kit::sized(k.ty.ui, 13.0))
                                    .color(t.card.quote_kicker)
                                    .wrap(),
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
                        col().w_full().gap(10.0).child(hairline(k)).child(
                            row()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .child(
                                    text(format!("{word_count} {word_label}"))
                                        .font(inkling_rune_kit::sized(k.ty.mono, 11.0))
                                        .color(t.faint),
                                )
                                .child(save_status(s.detail_dirty, k)),
                        ),
                    ),
            )
    };

    col()
        .key("detail-root")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(header)
        .child(main_body)
}

/// Dot plus label: a filled accent dot while edits are pending, a faint one once saved.
fn save_status(dirty: bool, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let (dot, label, ink) = if dirty {
        (t.accent, "Unsaved edits", t.accent_strong)
    } else {
        (t.faint, "Saved", t.faint)
    };
    row()
        .items_center()
        .gap(6.0)
        .child(el().size(6.0, 6.0).radius(3.0).fill(dot))
        .child(
            text(label)
                .font(inkling_rune_kit::sized(k.ty.small, 11.5))
                .color(ink),
        )
}

/// One segment of the reader Measure control; the parent row draws the shared track.
fn reader_width_segment(option: ReaderWidth, current: ReaderWidth, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let active = option == current;
    let segment = row()
        .key(format!("reader-width-{option:?}"))
        .role("button")
        .focusable(true)
        .min_h(26.0)
        .min_w(44.0)
        .center()
        .px(12.0)
        .radius(6.0)
        .on_press(move |app: &mut InklingApp| app.set_reader_width(option))
        .child(
            text(option.label())
                .font(inkling_rune_kit::sized(k.ty.small_medium, 11.5))
                .color(if active { t.ink_strong } else { t.muted }),
        );
    if active {
        segment.fill(t.raised).border(1.0, t.border_strong)
    } else {
        segment
    }
}
