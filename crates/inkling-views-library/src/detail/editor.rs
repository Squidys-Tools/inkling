//! Item Detail view with Editorial Markdown Reader and Focus Note Editor (`Cmd+S` to save).

use super::source_actions::source_actions;
use crate::cards::picture_frame;
use inkling_app_state::{DeleteTarget, InklingApp, ReaderWidth, picture_path};
use inkling_protocol::ItemKind;
use inkling_rune_kit::{InklingTokens, hairline, kind_eyebrow, section_eyebrow};
use rune::{El, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, Markdown, TextArea, TextInput};

/// Renders the dedicated Item Detail + Reader + Focus Note Editor workspace.
#[must_use]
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

    let has_article = card.has_article_content || s.library.articles.contains_key(&card.id);
    let header = detail_header_bar(s, card, has_article, k);
    let main_body = if s.reader_mode && has_article {
        detail_reader_body(s, card, k)
    } else {
        detail_editor_body(s, card, k)
    };

    col()
        .key("detail-root")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(header)
        .child(main_body)
}

fn detail_header_bar(
    s: &InklingApp,
    card: &inkling_protocol::LibraryCard,
    has_article: bool,
    k: &Kit,
) -> El {
    let t = k.ext::<InklingTokens>();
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

    row()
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
        .child(detail_header_actions(s, card, has_article, k))
}

fn detail_header_actions(
    s: &InklingApp,
    card: &inkling_protocol::LibraryCard,
    has_article: bool,
    k: &Kit,
) -> El {
    let id_for_archive = card.id.clone();
    let id_for_delete = card.id.clone();
    let archived = card.archived;

    row()
        .items_center()
        .gap(6.0)
        .children(source_actions(s, card, k))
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
                    app.ask_to_delete(DeleteTarget::Item(id_for_delete.clone()));
                })
                .build(k)
                .key("detail-delete-forever-btn")
        } else {
            el().size(0.0, 0.0)
        })
}

fn detail_reader_body(s: &InklingApp, card: &inkling_protocol::LibraryCard, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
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
                .w_full()
                .max_w(current.max_width())
                .min_w(0.0)
                .gap(20.0)
                .child(width_controls)
                .child(hairline(k))
                .child(Markdown::new(md).selectable(true).build(k)),
        )
}

fn detail_editor_body(s: &InklingApp, card: &inkling_protocol::LibraryCard, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let word_count = s.detail_body.text.split_whitespace().count();
    let word_label = if word_count == 1 { "word" } else { "words" };
    let picture = picture_path(card)
        .map(|_| picture_frame(card, &s.pictures, 360.0, None, el().w_full().h(360.0)));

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
                .w_full()
                .max_w(680.0)
                .min_w(0.0)
                .gap(20.0)
                .children(picture)
                .child(
                    TextInput::new(&s.detail_title)
                        .label("Item title")
                        .placeholder("Untitled")
                        .large()
                        .width(None)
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
                                text(card.description.as_deref().unwrap_or("Attribution"))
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
                        .width(None)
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
