//! Ways out to where an item came from: its web page, and the file the library keeps.

use inkling_app_state::{InklingApp, ToastNotice};
use inkling_protocol::LibraryCard;
use rune::{El, Tx};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

const NO_OPEN: &str = "Couldn\u{2019}t open the link.";
const NO_SHOW: &str = "Couldn\u{2019}t show this file.";

pub(super) fn source_actions(s: &InklingApp, card: &LibraryCard, k: &Kit) -> Vec<El> {
    let button = |label: &str| {
        Button::new(label.to_owned())
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Regular)
    };
    let mut actions = Vec::new();

    if let Some(url) = card
        .source_url
        .clone()
        .filter(|url| url.starts_with("http://") || url.starts_with("https://"))
    {
        let open = url.clone();
        actions.push(
            button("Open original")
                .on_press(move |app: &mut InklingApp, tx: &mut Tx| open_link(app, tx, &open))
                .build(k)
                .key("detail-open-link-btn"),
        );
        actions.push(
            button("Copy link")
                .on_press(move |app: &mut InklingApp, tx: &mut Tx| {
                    tx.copy(url.clone());
                    app.toast = Some(ToastNotice::info("Link copied"));
                })
                .build(k)
                .key("detail-copy-link-btn"),
        );
    }

    if let Some(path) = card
        .local_asset_path
        .as_deref()
        .and_then(|path| s.pictures.file(path))
    {
        actions.push(
            button("Show in folder")
                .on_press(move |app: &mut InklingApp, tx: &mut Tx| {
                    if tx.reveal_path(&path).is_err() {
                        app.toast = Some(ToastNotice::error(NO_SHOW));
                    }
                })
                .build(k)
                .key("detail-show-file-btn"),
        );
    }
    actions
}

fn open_link(app: &mut InklingApp, tx: &mut Tx, url: &str) {
    let asked = tx.open_url_then(url, |app: &mut InklingApp, result, _| {
        if result.is_err() {
            app.toast = Some(ToastNotice::error(NO_OPEN));
        }
    });
    if asked.is_err() {
        app.toast = Some(ToastNotice::error(NO_OPEN));
    }
}
