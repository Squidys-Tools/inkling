//! Item Detail stage, minimal Editorial Article Reader, and Focus Note Editor (`Cmd+S` to save).

use super::note_page::note_page;
use super::saved_page::saved_page;
use super::source_actions::{open_link, source_actions};
use crate::cards::{book_cover_size, picture_frame_rounded, post_picture_grid};
use inkling_app_state::{
    DeleteTarget, InklingApp, ReaderWidth, pdf_path, picture_path, video_path,
};
use inkling_protocol::{ItemKind, LibraryCard};
use inkling_rune_kit::{InklingTokens, hairline, icons, kind_label};
use rune::{
    Color, Cursor, El, InputCause, Player, PlayerState, SurfaceFit, Tx, col, el, icon, row, text,
};
use rune_kit::{
    Button, ButtonVariant, ControlSize, Kit, Markdown, MissingImage, Slider, Stage, TextArea,
    TextInput,
};

/// Renders the Item Detail stage, Editorial Reader, or Focus Note Editor.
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
    let pdf = pdf_path(card);
    let video = video_path(card);
    let has_stage = pdf.is_some() || video.is_some();
    let kind = ItemKind::parse_or_default(&card.kind);
    let written = kind == ItemKind::Note && !s.detail_body.text.trim().is_empty();
    if s.reader_mode && has_article && !has_stage && !written {
        return detail_reader_view(s, card, k);
    }

    let stage = match kind {
        ItemKind::Image => detail_image_stage(s, card, k),
        ItemKind::Pdf if s.reader_mode && pdf.is_some() => {
            detail_pdf_stage(s, card, pdf.unwrap_or_default(), k)
        }
        ItemKind::Video if s.reader_mode && video.is_some() => {
            detail_video_stage(s, card, video.unwrap_or_default(), k)
        }
        ItemKind::Quote => detail_quote_stage(s, card, k),
        ItemKind::Note if s.reader_mode && written => note_page(s, card, k),
        ItemKind::Note => detail_editor_body(s, card, k),
        _ if s.reader_mode => saved_page(s, card, k),
        _ => detail_editor_body(s, card, k),
    };
    // What the toggle leads back to from the editor.
    let shown = if video_path(card).is_some() {
        Some("Watch")
    } else if has_article || has_stage || written {
        Some("Read")
    } else {
        (!matches!(kind, ItemKind::Note | ItemKind::Image | ItemKind::Quote)).then_some("View")
    };

    col()
        .key("detail-root")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(t.item.stage)
        .child(detail_quiet_bar(s, card, shown, k))
        .child(stage)
}

fn detail_quiet_bar(
    s: &InklingApp,
    card: &LibraryCard,
    shown: Option<&'static str>,
    k: &Kit,
) -> El {
    let t = k.ext::<InklingTokens>();
    let (prev_id, next_id) = s.adjacent_item_ids(&card.id);
    let id_for_archive = card.id.clone();
    let id_for_delete = card.id.clone();
    let archived = card.archived;

    let mut left = row().items_center().gap(6.0).child(
        Button::new("Back")
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Regular)
            .on_press(InklingApp::close_item)
            .build(k)
            .key("detail-back-btn"),
    );
    if let Some(pid) = prev_id {
        left = left.child(
            Button::new("Prev")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp| app.open_item(pid.clone()))
                .build(k)
                .key("detail-prev-btn"),
        );
    }
    if let Some(nid) = next_id {
        left = left.child(
            Button::new("Next")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp| app.open_item(nid.clone()))
                .build(k)
                .key("detail-next-btn"),
        );
    }

    let mut right = row()
        .items_center()
        .gap(6.0)
        .children(source_actions(s, card, k));
    if let Some(shown) = shown {
        right = right.child(
            Button::new(if s.reader_mode { "Edit" } else { shown })
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(|app: &mut InklingApp| app.reader_mode = !app.reader_mode)
                .build(k)
                .key("detail-reader-toggle"),
        );
    }
    right = right
        .child(
            Button::new("Save")
                .variant(if s.detail_dirty {
                    ButtonVariant::Submit
                } else {
                    ButtonVariant::Ghost
                })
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
                    ButtonVariant::Ghost
                })
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp| {
                    app.set_item_archived(&id_for_archive, !archived);
                })
                .build(k)
                .key("detail-archive-btn"),
        );
    if archived {
        right = right.child(
            Button::new("Delete forever")
                .variant(ButtonVariant::Danger)
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp| {
                    app.ask_to_delete(DeleteTarget::Item(id_for_delete.clone()));
                })
                .build(k)
                .key("detail-delete-forever-btn"),
        );
    }

    row()
        .key("detail-header")
        .w_full()
        .items_center()
        .justify_between()
        .px(20.0)
        .py(10.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(left)
        .child(right)
}

/// Editorial Reader matching Inkling's minimal `<` top-left chevron and floating bottom pill.
fn detail_reader_view(s: &InklingApp, card: &LibraryCard, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    // With its paragraphs, headings and links where the page's own are still kept.
    let formatted = s
        .library
        .formatted
        .as_ref()
        .filter(|(id, _)| *id == card.id);
    let md = formatted
        .map(|(_, markdown)| markdown)
        .or_else(|| s.library.articles.get(&card.id))
        .cloned()
        .unwrap_or_else(|| s.detail_body.text.clone());
    let title = card.title.as_deref().unwrap_or("Untitled article");
    let source = card
        .source_label
        .as_deref()
        .or(card.source_url.as_deref())
        .unwrap_or("");
    let mins = card
        .metadata
        .reading_minutes
        .as_ref()
        .and_then(serde_json::Value::as_u64)
        .map(|m| format!("{m} min read"));
    let meta_line = match (source.is_empty(), mins) {
        (false, Some(m)) => format!("{source} · {m}"),
        (false, None) => source.to_owned(),
        (true, Some(m)) => m,
        (true, None) => String::new(),
    };
    let current = s.settings.reader_width;

    let mut article_col = col()
        .w_full()
        .max_w(current.max_width())
        .min_w(0.0)
        .gap(16.0)
        .child(
            text(title)
                .font(inkling_rune_kit::sized(k.ty.body_medium, 26.0))
                .color(t.ink_strong)
                .wrap(),
        );
    if !meta_line.is_empty() {
        article_col = article_col.child(
            text(meta_line)
                .font(inkling_rune_kit::sized(k.ty.small, 12.5))
                .color(t.muted),
        );
    }
    let held = s.pictures.held();
    let words = Markdown::new(md)
        .selectable(true)
        .images(move |path| held.get(path).cloned())
        .missing_image(MissingImage::Hidden)
        .image_frame(|picture, _| picture.cursor(Cursor::Default))
        .on_link_tx(|app: &mut InklingApp, url, tx| {
            if url.starts_with("http://") || url.starts_with("https://") {
                open_link(app, tx, url);
            }
        });
    article_col = article_col.child(el().pt(8.0).child(words.build(k)));

    col()
        .key("detail-root")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(t.frame)
        .child(
            row().w_full().px(20.0).pt(14.0).pb(4.0).child(
                Button::new("Back")
                    .variant(ButtonVariant::Ghost)
                    .control_size(ControlSize::Regular)
                    .on_press(InklingApp::close_item)
                    .build(k)
                    .key("detail-back-btn"),
            ),
        )
        .child(
            col()
                .key("detail-reader-scroll")
                .grow(1.0)
                .min_h(0.0)
                .h_full()
                .scroll(rune::ScrollSpec::default())
                .items_center()
                .px(40.0)
                .pt(20.0)
                .pb(48.0)
                .child(article_col),
        )
        .child(
            row()
                .w_full()
                .justify_center()
                .pb(14.0)
                .child(reader_floating_bar(card, current, k)),
        )
}

fn reader_floating_bar(card: &LibraryCard, current: ReaderWidth, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let id_for_archive = card.id.clone();
    let archived = card.archived;
    row()
        .items_center()
        .gap(6.0)
        .px(10.0)
        .py(5.0)
        .radius(999.0)
        .fill(t.glass_thin)
        .border(1.0, t.glass_edge)
        .child(reader_width_segment(ReaderWidth::Narrow, current, k))
        .child(reader_width_segment(ReaderWidth::Comfortable, current, k))
        .child(reader_width_segment(ReaderWidth::Wide, current, k))
        .child(el().w(1.0).h(14.0).fill(t.border))
        .child(
            Button::new("Edit")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(|app: &mut InklingApp| app.reader_mode = !app.reader_mode)
                .build(k)
                .key("detail-reader-toggle"),
        )
        .child(
            Button::new("Save")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(InklingApp::save_active_detail)
                .build(k)
                .key("detail-save-btn"),
        )
        .child(
            Button::new(if archived { "Restore" } else { "Trash" })
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp| {
                    app.set_item_archived(&id_for_archive, !archived);
                })
                .build(k)
                .key("detail-archive-btn"),
        )
}

/// The picture on its own: a click or a pinch zooms into it, and a drag pans.
fn detail_image_stage(s: &InklingApp, card: &LibraryCard, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let title = card.title.as_deref().unwrap_or("Untitled image");
    let thumbnail = picture_path(card).map(str::to_owned);
    let path = card.local_asset_path.clone().or_else(|| thumbnail.clone());

    let content = match path.as_deref().and_then(|path| s.pictures.opened(path)) {
        Some((pixels, natural)) => {
            let picture = el()
                .key("detail-picture")
                .role("img")
                .label(title.to_owned())
                .pixels_fit(&pixels, SurfaceFit::Fill);
            let stage = Stage::new(|app: &mut InklingApp| &mut app.zoom, natural, picture)
                .backdrop_fill(Color::TRANSPARENT)
                .build_auto(&s.zoom, k);
            // Read after the stage is built, which measures the fit.
            let level = row()
                .px(12.0)
                .py(6.0)
                .radius(999.0)
                .fill(t.glass_thin)
                .border(1.0, t.glass_edge)
                .child(
                    text(format!("{}%", s.zoom.level()))
                        .font(inkling_rune_kit::sized(k.ty.mono, 11.5))
                        .color(t.ink_soft),
                )
                .pin(Some(12.0), None, None, Some(12.0));
            col().w_full().h_full().child(stage).child(level)
        }
        None => col().w_full().h_full().center().child(
            col()
                .w_full()
                .max_w(620.0)
                .h(360.0)
                .radius(12.0)
                .center()
                .fill(t.surface)
                .border(1.0, t.border)
                .gap(10.0)
                .child(icon(&icons::IMAGE, 32.0).color(t.kind.image))
                .child(
                    text(title.to_owned())
                        .font(inkling_rune_kit::sized(k.ty.body_medium, 16.0))
                        .color(t.ink_soft),
                ),
        ),
    };

    let mut holder = el().w_full().grow(1.0).min_h(0.0).child(content);
    if let Some(path) = path {
        holder = holder.key(format!("zoom-{path}")).on_visible(
            move |app: &mut InklingApp, visible, _| {
                if visible {
                    app.pictures.open(&path, thumbnail.as_deref());
                } else {
                    app.pictures.close(&path);
                }
            },
        );
    }

    col()
        .key("detail-editor-scroll")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .h_full()
        .px(16.0)
        .py(16.0)
        .child(holder)
}

/// Minutes and seconds, with hours once there are any.
fn clock(seconds: f64) -> String {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a length is not negative and far below 2^63 seconds"
    )]
    let whole = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (whole / 3600, whole / 60 % 60, whole % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Plays or pauses the video known as `path`.
fn toggle_video(app: &mut InklingApp, path: &str, tx: &mut Tx) {
    if let Some(player) = app.video.player(path) {
        if player.is_playing() {
            player.pause();
        } else {
            player.play();
            // Starts the clock beside the video.
            tx.wake_after(std::time::Duration::ZERO);
        }
    }
}

/// Play or pause, the position with a bar to move through it, and mute.
fn video_controls(player: &Player, path: &str, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let playing = player.is_playing();
    let time = player.time();
    let length = player.duration().filter(|length| *length > 0.0);
    #[allow(clippy::cast_possible_truncation, reason = "a fraction of one")]
    let through = length.map_or(0.0, |length| (time / length).clamp(0.0, 1.0) as f32);
    let muted = player.muted();
    let shown = length.map_or_else(
        || clock(time),
        |length| format!("{} / {}", clock(time), clock(length)),
    );
    let (to_play, to_seek, to_mute) = (path.to_owned(), path.to_owned(), path.to_owned());

    row()
        .w_full()
        .items_center()
        .gap(12.0)
        .child(
            Button::new(if playing { "Pause" } else { "Play" })
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp, tx: &mut Tx| {
                    toggle_video(app, &to_play, tx);
                })
                .build(k)
                .key("detail-video-play"),
        )
        .child(
            el().grow(1.0).min_w(0.0).child(
                Slider::new("detail-video-seek", through)
                    .label("Position in the video")
                    .hide_label()
                    .value_text(shown.clone())
                    .fill()
                    .on_change(move |app: &mut InklingApp, to: f32, _| {
                        if let Some(player) = app.video.player(&to_seek)
                            && let Some(length) = player.duration()
                        {
                            player.seek(f64::from(to) * length);
                        }
                    })
                    .build(k),
            ),
        )
        .child(
            text(shown)
                .font(inkling_rune_kit::sized(k.ty.mono, 11.5))
                .color(t.muted),
        )
        .child(
            Button::new(if muted { "Unmute" } else { "Mute" })
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp| {
                    if let Some(player) = app.video.player(&to_mute) {
                        player.set_muted(!muted);
                    }
                })
                .build(k)
                .key("detail-video-mute"),
        )
}

/// A saved video with its controls under it.
fn detail_video_stage(s: &InklingApp, card: &LibraryCard, path: &str, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let title = card.title.as_deref().unwrap_or("Untitled video");
    let mut content = col().w_full().grow(1.0).min_h(0.0).gap(12.0);

    match s.video.player(path) {
        Some(player) if !matches!(player.state(), PlayerState::Failed(_)) => {
            let to_click = path.to_owned();
            content = content
                .child(
                    el().key("detail-video")
                        .role("img")
                        .label(title.to_owned())
                        .w_full()
                        .grow(1.0)
                        .min_h(0.0)
                        .video(player, SurfaceFit::Fit)
                        .on_press(move |app: &mut InklingApp, tx: &mut Tx| {
                            toggle_video(app, &to_click, tx);
                        }),
                )
                .child(video_controls(player, path, k));
        }
        Some(_) => {
            content = content
                .items_center()
                .children(picture_path(card).map(|_| {
                    col().w_full().max_w(620.0).child(picture_frame_rounded(
                        card,
                        &s.pictures,
                        320.0,
                        12.0,
                        None,
                        el().w_full().h(320.0),
                    ))
                }))
                .child(
                    text(if cfg!(target_os = "linux") {
                        "This video can’t play here. Playing video needs GStreamer and its plugins."
                    } else {
                        "This video can’t play here."
                    })
                    .key("detail-video-failed")
                    .font(inkling_rune_kit::sized(k.ty.small, 12.5))
                    .color(t.muted)
                    .wrap(),
                );
        }
        None => {}
    }

    let path = path.to_owned();
    col()
        .key(format!("video-{path}"))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(32.0)
        .py(24.0)
        .on_visible(move |app: &mut InklingApp, visible, _| {
            if !visible {
                app.video.close(&path);
            } else if let Some(file) = app.pictures.file(&path) {
                app.video.open(&path, file);
            }
        })
        .child(content)
}

/// The widest a PDF's page shows.
const PDF_PAGE_WIDTH: f32 = 760.0;
const PDF_PAGE_GAP: f32 = 14.0;
const PDF_MARGIN_X: f32 = 32.0;
const PDF_MARGIN_TOP: f32 = 24.0;
const PDF_THUMB_WIDTH: f32 = 48.0;

/// A saved PDF's pages in one scrolling column, each drawn as it comes on screen.
fn detail_pdf_stage(s: &InklingApp, card: &LibraryCard, path: &str, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let sizes = s.pdf.sizes(path);
    let zoom = s.pdf.zoom();
    let width = (s.pdf.width * f32::from(zoom) / 100.0).round();
    let said = |words: String| {
        text(words)
            .font(inkling_rune_kit::sized(k.ty.small, 12.5))
            .color(t.muted)
    };

    let mut column = col().gap(PDF_PAGE_GAP).items_center().shrink_by(0.0);
    if s.pdf.unreadable(path) {
        column = column
            .w_full()
            .max_w(PDF_PAGE_WIDTH)
            .children(picture_path(card).map(|_| {
                picture_frame_rounded(card, &s.pictures, 320.0, 12.0, None, el().w_full().h(320.0))
            }))
            .child(said("This PDF can’t be shown here.".to_owned()));
    } else if sizes.is_empty() || width <= 0.0 {
        column = column.child(said("Opening…".to_owned()));
    } else {
        column = column.w(width);
        let count = sizes.len();
        for (index, &[page_width, page_height]) in sizes.iter().enumerate() {
            let mut page = el()
                .key(format!("pdf-page-{index}-{path}"))
                .role("img")
                .label(format!("Page {} of {count}", index + 1))
                .w(width)
                .h((width * page_height / page_width).round())
                .shrink_by(0.0)
                .fill(Color::WHITE);
            if let Some(pixels) = s.pdf.page(path, index) {
                page = page.pixels_fit(pixels, SurfaceFit::Fill);
            }
            let path = path.to_owned();
            column = column.child(page.on_visible(move |app: &mut InklingApp, visible, _| {
                if visible {
                    app.pdf.want(&path, index, false);
                } else {
                    app.pdf.leave(&path, index, false);
                }
            }));
        }
    }

    let mut scroll = col()
        .key("detail-pdf-scroll")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .h_full()
        .px(PDF_MARGIN_X)
        .py(PDF_MARGIN_TOP)
        .on_layout_tx(|app: &mut InklingApp, rect: [f32; 4], tx| {
            let fit = (rect[2] - 2.0 * PDF_MARGIN_X).clamp(0.0, PDF_PAGE_WIDTH);
            if (app.pdf.width - fit).abs() > 0.5 {
                app.pdf.width = fit;
            } else {
                tx.live_only();
            }
        })
        .child(column);
    // Pages wider than the room start at its edge, so that both sides can be scrolled to.
    scroll = if width > s.pdf.width {
        scroll.scroll_xy().items_start()
    } else {
        scroll.scroll(rune::ScrollSpec::default()).items_center()
    };

    let mut stage = row().w_full().grow(1.0).min_h(0.0);
    if sizes.len() > 1 {
        stage = stage.child(pdf_rail(s, path, sizes, width, k));
    }

    let bar = (!sizes.is_empty()).then(|| pdf_bar(s.pdf.current(path), sizes.len(), zoom, k));
    let path = path.to_owned();
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .key(format!("pdf-{path}"))
        .on_visible(move |app: &mut InklingApp, visible, _| {
            if !visible {
                app.pdf.close(&path);
            } else if !app.pdf.open_embedded(&path)
                && let Some(file) = app.pictures.file(&path)
            {
                app.pdf.open(&path, file);
            }
        })
        .children(bar)
        .child(stage.child(scroll))
}

/// The page on screen out of how many, and the zoom.
fn pdf_bar(current: usize, count: usize, zoom: u16, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let step = |shown: String, name: &'static str, steps: i8| {
        Button::new(shown)
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Small)
            .on_press(move |app: &mut InklingApp| {
                app.pdf.zoom_by(steps);
            })
            .build(k)
            .label(name)
            .key(format!("pdf-zoom-{steps}"))
    };
    let pages = if count == 1 {
        "1 page".to_owned()
    } else {
        format!("Page {} of {count}", current + 1)
    };
    row()
        .w_full()
        .shrink_by(0.0)
        .items_center()
        .justify_center()
        .gap(8.0)
        .py(6.0)
        .child(
            text(pages)
                .font(inkling_rune_kit::sized(k.ty.small, 12.5))
                .color(t.muted),
        )
        .child(step("−".to_owned(), "Zoom out", -1))
        .child(step(format!("{zoom}%"), "Fit to width", 0))
        .child(step("+".to_owned(), "Zoom in", 1))
}

/// A thumbnail of every page; pressing one goes to it.
fn pdf_rail(s: &InklingApp, path: &str, sizes: &[[f32; 2]], width: f32, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let current = s.pdf.current(path);
    let mut rail = col()
        .key("detail-pdf-rail")
        .w(PDF_THUMB_WIDTH + 24.0)
        .shrink_by(0.0)
        .h_full()
        .min_h(0.0)
        .items_center()
        .gap(10.0)
        .py(PDF_MARGIN_TOP)
        .scroll(rune::ScrollSpec::default());
    let mut top = 0.0;
    for (index, &[page_width, page_height]) in sizes.iter().enumerate() {
        let to = top;
        top += (width * page_height / page_width).round() + PDF_PAGE_GAP;
        let mut thumb = el()
            .key(format!("pdf-thumb-{index}"))
            .role("button")
            .label(format!("Go to page {}", index + 1))
            .w(PDF_THUMB_WIDTH)
            .h((PDF_THUMB_WIDTH * page_height / page_width).round())
            .shrink_by(0.0)
            .fill(Color::WHITE)
            .border(
                if index == current { 2.0 } else { 1.0 },
                if index == current {
                    t.ink_soft
                } else {
                    t.border
                },
            )
            .on_press(move |_: &mut InklingApp, tx: &mut rune::Tx| {
                tx.scroll_to_y("detail-pdf-scroll", to);
            });
        if let Some(pixels) = s.pdf.thumbnail(path, index) {
            thumb = thumb.pixels_fit(pixels, SurfaceFit::Fill);
        }
        let path = path.to_owned();
        rail = rail.child(thumb.on_visible(move |app: &mut InklingApp, visible, _| {
            if visible {
                app.pdf.want(&path, index, true);
            } else {
                app.pdf.leave(&path, index, true);
            }
        }));
    }
    rail
}

/// Centered warm quote artifact stage matching Inkling's classic quote presentation.
fn detail_quote_stage(s: &InklingApp, card: &LibraryCard, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let raw_quote = if s.detail_body.text.trim().is_empty() {
        s.detail_title.text.trim()
    } else {
        s.detail_body.text.trim()
    };
    let display_quote = if raw_quote.starts_with('“') || raw_quote.starts_with('"') {
        raw_quote.to_owned()
    } else {
        format!("“{raw_quote}”")
    };
    let attribution = card.description.as_deref().unwrap_or("").trim();

    let mut stage_card = col()
        .w_full()
        .max_w(440.0)
        .min_w(0.0)
        .px(32.0)
        .py(36.0)
        .gap(14.0)
        .radius(18.0)
        .fill(t.card.words)
        .border(1.0, t.card.words_edge)
        .child(
            text("“")
                .font(inkling_rune_kit::sized(k.ty.body_medium, 56.0))
                .color(t.card.quote_mark),
        )
        .child(
            text(display_quote)
                .font(inkling_rune_kit::sized(k.ty.body_medium, 19.0))
                .color(t.card.quote_text)
                .wrap(),
        );

    if !attribution.is_empty() {
        let attr_line = if attribution.starts_with('—') || attribution.starts_with('-') {
            attribution.to_owned()
        } else {
            format!("— {attribution}")
        };
        stage_card = stage_card
            .child(
                row()
                    .w_full()
                    .justify_end()
                    .pt(28.0)
                    .child(el().w(120.0).h(1.0).fill(t.card.quote_rule)),
            )
            .child(
                row().w_full().justify_end().child(
                    text(attr_line)
                        .font(inkling_rune_kit::sized(k.ty.mono, 11.0))
                        .color(t.card.quote_kicker),
                ),
            );
    }

    col()
        .key("detail-editor-scroll")
        .grow(1.0)
        .min_h(0.0)
        .h_full()
        .scroll(rune::ScrollSpec::default())
        .center()
        .px(40.0)
        .py(32.0)
        .child(stage_card)
}

/// The pictures an opened post keeps of its own.
fn post_pictures(s: &InklingApp, card: &LibraryCard, k: &Kit) -> Option<El> {
    let media = card.metadata.social.as_ref()?.get("media");
    post_picture_grid(card, media, &s.pictures, [680.0, 360.0], k)
}

/// The pictures of the post it quotes.
fn quoted_pictures(s: &InklingApp, card: &LibraryCard, k: &Kit) -> Option<El> {
    let t = k.ext::<InklingTokens>();
    let media = card.metadata.social.as_ref()?.get("quote")?.get("media");
    let pictures = post_picture_grid(card, media, &s.pictures, [680.0, 240.0], k)?;
    Some(
        col()
            .w_full()
            .gap(6.0)
            .child(
                text("In the quoted post")
                    .font(inkling_rune_kit::sized(k.ty.small, 11.0))
                    .color(t.muted),
            )
            .child(pictures),
    )
}

fn detail_editor_body(s: &InklingApp, card: &LibraryCard, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let word_count = s.detail_body.text.split_whitespace().count();
    let word_label = if word_count == 1 { "word" } else { "words" };
    let placeholder = || el().w_full().h(320.0);
    let picture = picture_path(card).map(|_| {
        // A book's cover is shown whole, not cropped to the width of the page.
        let book = ItemKind::parse_or_default(&card.kind) == ItemKind::Book;
        match book.then(|| book_cover_size(card, 320.0)).flatten() {
            Some([width, height]) => {
                col()
                    .w_full()
                    .items_center()
                    .child(el().w(width).child(picture_frame_rounded(
                        card,
                        &s.pictures,
                        height,
                        8.0,
                        None,
                        placeholder(),
                    )))
            }
            None => picture_frame_rounded(card, &s.pictures, 320.0, 12.0, None, placeholder()),
        }
    });
    // A post shows every picture it keeps, and those of the post it quotes under their name.
    let picture = post_pictures(s, card, k).or(picture);
    col()
        .key("detail-editor-scroll")
        .grow(1.0)
        .min_h(0.0)
        .h_full()
        .scroll(rune::ScrollSpec::default())
        .items_center()
        .px(40.0)
        .pt(32.0)
        .pb(56.0)
        .child(
            col()
                .w_full()
                .max_w(680.0)
                .min_w(0.0)
                .gap(18.0)
                .children(picture)
                .children(quoted_pictures(s, card, k))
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
                    TextArea::new(s.rich_note().map_or(&s.detail_body, |note| &note.edit))
                        .label("Item content")
                        .placeholder("Write thoughts, excerpts, or markdown notes…")
                        .rows(14)
                        .width(None)
                        .return_inserts_newline(true)
                        .on_edit(InklingApp::note_field)
                        .on_change(|app: &mut InklingApp, tx| {
                            app.rich_note_changed(matches!(
                                tx.input_cause(),
                                Some(InputCause::Typed | InputCause::ImeCommit)
                            ));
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
                                text(format!(
                                    "{} · {word_count} {word_label}",
                                    kind_label(ItemKind::parse_or_default(&card.kind))
                                ))
                                .font(inkling_rune_kit::sized(k.ty.mono, 11.0))
                                .color(t.faint),
                            )
                            .child(save_status(s.detail_dirty, k)),
                    ),
                ),
        )
}

fn save_status(dirty: bool, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    row()
        .items_center()
        .gap(6.0)
        .child(
            el().size(6.0, 6.0)
                .radius(3.0)
                .fill(if dirty { t.accent } else { t.faint }),
        )
        .child(
            text(if dirty { "Unsaved" } else { "Saved" })
                .font(inkling_rune_kit::sized(k.ty.small, 11.5))
                .color(if dirty { t.accent_strong } else { t.faint }),
        )
}

fn reader_width_segment(option: ReaderWidth, current: ReaderWidth, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let active = option == current;
    let base = row()
        .key(format!("reader-width-{option:?}"))
        .role("button")
        .focusable(true)
        .min_h(26.0)
        .min_w(44.0)
        .center()
        .px(10.0)
        .radius(999.0)
        .on_press(move |app: &mut InklingApp| app.set_reader_width(option))
        .child(
            text(option.label())
                .font(inkling_rune_kit::sized(k.ty.small_medium, 11.0))
                .color(if active { t.ink_strong } else { t.muted }),
        );
    if active { base.fill(t.hover) } else { base }
}
