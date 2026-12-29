//! Quick Capture modal dialog (Note, Quote, Web Link, Import).

use crate::settings::choose_bookmarks_file;
use inkling_app_state::{CaptureTab, InklingApp, ToastNotice};
use inkling_rune_kit::{InklingTokens, hairline, icons};
use rune::{El, FileDialogOptions, Tx, col, row, text};
use rune_kit::{
    Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, TextArea, TextInput,
};

/// Renders the Quick Capture modal dialog for `tab`.
#[must_use]
pub fn capture_modal_view(s: &InklingApp, tab: CaptureTab, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();

    let mut card = col()
        .key("capture-modal")
        .w(540.0)
        .h(520.0)
        .padding(24.0)
        .gap(16.0)
        .radius(18.0)
        .fill(t.surface)
        .border(1.0, t.border_strong)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    text("Add to library")
                        .font(inkling_rune_kit::sized(k.ty.body_medium, 17.0))
                        .color(t.ink_strong),
                )
                .child(
                    IconButton::new(&icons::CLOSE)
                        .variant(IconButtonVariant::GhostMuted)
                        .control_size(ControlSize::Regular)
                        .label("Close capture dialog")
                        .on_press(InklingApp::close_modal)
                        .build(k)
                        .key("capture-close-btn"),
                ),
        )
        .child(capture_tab_strip(tab, k))
        .child(
            col()
                .key("capture-body-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default())
                .child(capture_tab_body(s, tab, k)),
        );

    if let Some(ref err) = s.capture.validation_error {
        card = card.child(
            text(err)
                .key("capture-validation-error")
                .font(inkling_rune_kit::sized(k.ty.small_medium, 12.0))
                .color(t.danger),
        );
    }

    card.child(from_this_computer(tab, k))
        .child(hairline(k))
        .child(capture_modal_footer(tab, k))
}

/// The ways to add something that is already on this computer.
fn from_this_computer(tab: CaptureTab, k: &Kit) -> El {
    row()
        .w_full()
        .items_center()
        .gap(8.0)
        // The Import tab has its own file button, for bookmark exports.
        .children((tab != CaptureTab::Import).then(|| {
            Button::new("Choose files\u{2026}")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Regular)
                .on_press(choose_files)
                .build(k)
                .key("capture-files-btn")
        }))
        .child(
            Button::new("Screenshot")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Regular)
                .on_press(InklingApp::take_screenshot)
                .build(k)
                .key("capture-screenshot-btn"),
        )
}

fn capture_tab_strip(tab: CaptureTab, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    // Segmented strip: a sunken track holding equal-width tabs; the active tab is raised.
    let mut tabs = row()
        .w_full()
        .items_center()
        .gap(2.0)
        .padding(3.0)
        .radius(10.0)
        .fill(t.sunken)
        .border(1.0, t.border);
    for candidate in CaptureTab::ALL {
        let active = candidate == tab;
        tabs = tabs.child(
            row()
                .key(format!("capture-tab-{candidate:?}"))
                .role("tab")
                .label(candidate.label())
                .a11y_selected(active)
                .focusable(true)
                .grow(1.0)
                .h(30.0)
                .center()
                .radius(7.0)
                .fill(if active {
                    t.raised
                } else {
                    rune::Color::TRANSPARENT
                })
                .border(
                    1.0,
                    if active {
                        t.border_strong
                    } else {
                        rune::Color::TRANSPARENT
                    },
                )
                .on_press(move |app: &mut InklingApp| app.open_capture(candidate))
                .child(
                    text(candidate.label())
                        .font(if active {
                            inkling_rune_kit::sized(k.ty.small_medium, 12.5)
                        } else {
                            inkling_rune_kit::sized(k.ty.small, 12.5)
                        })
                        .color(if active { t.ink_strong } else { t.muted }),
                ),
        );
    }
    tabs
}

fn capture_tab_body(s: &InklingApp, tab: CaptureTab, k: &Kit) -> El {
    match tab {
        CaptureTab::Note => col()
            .w_full()
            .gap(12.0)
            .child(
                TextInput::new(&s.capture.note_title)
                    .label("Note title")
                    .placeholder("Title (optional)")
                    .width(Some(480.0))
                    .on_edit(|app: &mut InklingApp| &mut app.capture.note_title)
                    .build(k)
                    .key("capture-note-title"),
            )
            .child(
                TextArea::new(&s.capture.note_body)
                    .label("Note body")
                    .placeholder("Write a note in plain text or Markdown…")
                    .rows(7)
                    .width(Some(480.0))
                    .return_inserts_newline(true)
                    .on_edit(|app: &mut InklingApp| &mut app.capture.note_body)
                    .build(k)
                    .key("capture-note-body"),
            ),
        CaptureTab::Quote => col()
            .w_full()
            .gap(12.0)
            .child(
                TextArea::new(&s.capture.quote_text)
                    .label("Quote text")
                    .placeholder("Paste or type the passage…")
                    .rows(5)
                    .width(Some(480.0))
                    .return_inserts_newline(true)
                    .on_edit(|app: &mut InklingApp| &mut app.capture.quote_text)
                    .build(k)
                    .key("capture-quote-text"),
            )
            .child(
                TextInput::new(&s.capture.quote_attribution)
                    .label("Quote attribution")
                    .placeholder("Author or book title (optional)")
                    .width(Some(480.0))
                    .on_edit(|app: &mut InklingApp| &mut app.capture.quote_attribution)
                    .build(k)
                    .key("capture-quote-attribution"),
            )
            .child(
                TextInput::new(&s.capture.quote_source_url)
                    .label("Quote source URL")
                    .placeholder("https://… (optional)")
                    .width(Some(480.0))
                    .on_edit(|app: &mut InklingApp| &mut app.capture.quote_source_url)
                    .build(k)
                    .key("capture-quote-url"),
            ),
        CaptureTab::Url => col()
            .w_full()
            .gap(12.0)
            .child(
                TextInput::new(&s.capture.url_input)
                    .label("Web link URL")
                    .placeholder("https://example.org/article")
                    .width(Some(480.0))
                    .on_edit(|app: &mut InklingApp| &mut app.capture.url_input)
                    .build(k)
                    .key("capture-url-input"),
            )
            .child(
                TextInput::new(&s.capture.url_title)
                    .label("Optional custom title")
                    .placeholder("Custom title (optional)")
                    .width(Some(480.0))
                    .on_edit(|app: &mut InklingApp| &mut app.capture.url_title)
                    .build(k)
                    .key("capture-url-title"),
            ),
        CaptureTab::Import => import_form(s, k),
    }
}

fn import_form(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    col()
            .w_full()
            .gap(12.0)
            .child(
                text("Paste URLs, Markdown links, Netscape HTML bookmarks, or Pocket/Raindrop/Readwise CSV.")
                    .font(inkling_rune_kit::sized(k.ty.small, 12.5))
                    .color(t.muted)
                    .wrap(),
            )
            .child(
                TextArea::new(&s.capture.import_urls)
                    .label("Bookmarks or URLs to import")
                    .placeholder("https://example.org/one\n<DT><A HREF=\"https://example.org/two\">Example</A>")
                    .rows(7)
                    .width(Some(480.0))
                    .return_inserts_newline(true)
                    .on_edit(|app: &mut InklingApp| &mut app.capture.import_urls)
                    .build(k)
                    .key("capture-import-urls"),
            )
            .child(
                row().child(
                    Button::new("Or Choose a File…")
                        .variant(ButtonVariant::Neutral)
                        .control_size(ControlSize::Regular)
                        .on_press(|_: &mut InklingApp, tx: &mut Tx| choose_bookmarks_file(tx))
                        .build(k)
                        .key("capture-import-file-btn"),
                ),
            )
}

/// Asks for files with the system's picker and saves each one, as dropping them does.
fn choose_files(_: &mut InklingApp, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Add files to inkling".to_owned(),
        ..FileDialogOptions::default()
    };
    tx.open_files(options, |app: &mut InklingApp, answer, _| match answer {
        Ok(Some(files)) => {
            app.close_modal();
            app.add_files(&files);
        }
        Ok(None) => {}
        Err(error) => app.toast = Some(ToastNotice::error(error.to_string())),
    });
}

fn capture_modal_footer(tab: CaptureTab, k: &Kit) -> El {
    row()
        .key("capture-footer")
        .w_full()
        .items_center()
        .justify_between()
        .gap(8.0)
        .child(
            row().items_center().gap(8.0).child(
                Button::new("Blank untitled note")
                    .variant(ButtonVariant::Neutral)
                    .control_size(ControlSize::Regular)
                    .on_press(InklingApp::create_untitled_note_and_open)
                    .build(k)
                    .key("capture-untitled-btn"),
            ),
        )
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(
                    Button::new("Cancel")
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Regular)
                        .on_press(InklingApp::close_modal)
                        .build(k)
                        .key("capture-cancel-btn"),
                )
                .child(
                    Button::new(match tab {
                        CaptureTab::Import => "Import Bookmarks",
                        _ => "Save to Library",
                    })
                    .variant(ButtonVariant::Submit)
                    .control_size(ControlSize::Regular)
                    .on_press(move |app: &mut InklingApp| app.submit_capture(tab))
                    .build(k)
                    .key("capture-submit-btn"),
                ),
        )
}
