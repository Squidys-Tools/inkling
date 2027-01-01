//! The right-click menu on a card: open it, follow it out, file it in Piles, or throw it away.

use inkling_app_state::{CardMenu, DeleteTarget, InklingApp, Route, ToastNotice};
use inkling_protocol::{LibraryCard, SpaceKind};
use rune::{El, Tx, el};
use rune_kit::{Kit, Menu, MenuItem, context_menu};

use crate::detail::{open_link, web_link};

/// The open card menu, if any: its anchor is returned and its surface pushed onto `layer`.
#[must_use]
pub fn card_menu_el(s: &InklingApp, k: &Kit, layer: &mut Vec<El>) -> Option<El> {
    let menu = s.card_menu.as_ref()?;
    let cards: Vec<&LibraryCard> = menu
        .ids
        .iter()
        .filter_map(|id| s.library.card_by_id(id))
        .collect();
    let first = *cards.first()?;
    let ids = menu.ids.clone();
    let mut built = context_menu("card-menu", el(), Some(menu.at))
        .label("Item actions")
        .min_width(220.0)
        .on_close(|app: &mut InklingApp| app.card_menu = None);

    if cards.len() == 1 {
        let id = first.id.clone();
        built = built.item(item("Open", "card-menu-open").on_select(
            move |app: &mut InklingApp| {
                app.card_menu = None;
                app.open_item(id.clone());
            },
        ));
        if let Some(url) = web_link(first) {
            built = built.item(item("Open original", "card-menu-open-link").on_select_tx(
                move |app: &mut InklingApp, tx: &mut Tx| {
                    app.card_menu = None;
                    open_link(app, tx, &url);
                },
            ));
        }
    }

    built = hand_over_items(s, menu, &cards, built);

    let mut piles = s
        .library
        .spaces
        .iter()
        .filter(|space| space.kind == SpaceKind::Regular)
        .peekable();
    if piles.peek().is_some() {
        built = built.separator().group_label("Piles");
        for pile in piles {
            let pile_id = pile.id.clone();
            let targets = ids.clone();
            built = built.item(
                MenuItem::new(pile.name.clone())
                    .key(format!("card-menu-pile-{}", pile.id))
                    .checked(s.all_in_pile(&pile.id, &ids))
                    .on_select(move |app: &mut InklingApp| {
                        app.card_menu = None;
                        app.file_in_pile(&pile_id, &targets);
                    }),
            );
        }
    }

    built = trail_items(s, &cards, built);

    let archived = first.archived;
    let label = if archived { "Restore" } else { "Move to Trash" };
    built = built.separator().item(
        item(label, "card-menu-archive")
            .danger(!archived)
            .on_select(move |app: &mut InklingApp| {
                app.card_menu = None;
                app.set_items_archived(&ids, !archived);
            }),
    );
    if let [only] = cards.as_slice()
        && only.archived
    {
        let id = only.id.clone();
        built = built.item(
            item("Delete permanently", "card-menu-delete")
                .danger(true)
                .on_select(move |app: &mut InklingApp| {
                    app.card_menu = None;
                    app.ask_to_delete(DeleteTarget::Item(id.clone()));
                }),
        );
    }

    Some(built.build(k, layer))
}

/// Taking things out of the open Trail, and letting a Trail have back what was taken out.
fn trail_items(s: &InklingApp, cards: &[&LibraryCard], mut built: Menu) -> Menu {
    let ids: Vec<String> = cards.iter().map(|card| card.id.clone()).collect();
    let mut open = None;
    let mut taken_from = Vec::new();
    for trail in s
        .library
        .spaces
        .iter()
        .filter(|space| space.kind == SpaceKind::Smart)
    {
        if ids.iter().any(|id| s.library.excluded_from(&trail.id, id)) {
            taken_from.push(trail);
        } else if matches!(&s.route, Route::Space(id) if *id == trail.id) {
            open = Some(trail);
        }
    }
    if open.is_none() && taken_from.is_empty() {
        return built;
    }
    built = built.separator();
    if let Some(trail) = open {
        let (trail_id, targets) = (trail.id.clone(), ids.clone());
        built = built.item(
            item(
                &format!("Remove from {}", trail.name),
                "card-menu-trail-remove",
            )
            .on_select(move |app: &mut InklingApp| {
                app.card_menu = None;
                app.remove_from_trail(&trail_id, &targets);
            }),
        );
    }
    for trail in taken_from {
        let (trail_id, targets) = (trail.id.clone(), ids.clone());
        built = built.item(
            item(
                &format!("Add back to {}", trail.name),
                &format!("card-menu-trail-add-{}", trail.id),
            )
            .on_select(move |app: &mut InklingApp| {
                app.card_menu = None;
                app.allow_in_trail(&trail_id, &targets);
            }),
        );
    }
    built
}

/// Taking things elsewhere: their links, the picture, and where the file is.
fn hand_over_items(
    s: &InklingApp,
    menu: &CardMenu,
    cards: &[&LibraryCard],
    mut built: Menu,
) -> Menu {
    let Some(first) = cards.first() else {
        return built;
    };
    let links: Vec<String> = cards.iter().filter_map(|card| web_link(card)).collect();
    if !links.is_empty() {
        let label = if links.len() == 1 {
            "Copy link"
        } else {
            "Copy links"
        };
        built = built.item(item(label, "card-menu-copy-link").on_select_tx(
            move |app: &mut InklingApp, tx: &mut Tx| {
                app.card_menu = None;
                tx.copy(links.join("\n"));
                app.toast = Some(ToastNotice::info(if links.len() == 1 {
                    "Link copied".to_owned()
                } else {
                    format!("{} links copied", links.len())
                }));
            },
        ));
    }

    if let Some(picture) = menu.picture.clone() {
        built = built.item(item("Copy image", "card-menu-copy-image").on_select_tx(
            move |app: &mut InklingApp, tx: &mut Tx| {
                app.card_menu = None;
                tx.copy_image_then(&picture, |app: &mut InklingApp, copied, _| {
                    app.toast = Some(match copied {
                        Ok(()) => ToastNotice::info("Image copied".to_owned()),
                        Err(_) => ToastNotice::error("Couldn\u{2019}t copy this image."),
                    });
                });
            },
        ));
    }

    if cards.len() == 1
        && let Some(path) = first
            .local_asset_path
            .as_deref()
            .and_then(|path| s.pictures.file(path))
    {
        built = built.item(item("Show in folder", "card-menu-show-file").on_select_tx(
            move |app: &mut InklingApp, tx: &mut Tx| {
                app.card_menu = None;
                if tx.reveal_path(&path).is_err() {
                    app.toast = Some(ToastNotice::error("Couldn\u{2019}t show this file."));
                }
            },
        ));
    }

    built
}

fn item(label: &str, key: &str) -> MenuItem {
    MenuItem::new(label).key(key)
}
