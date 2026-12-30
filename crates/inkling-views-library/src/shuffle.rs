//! Shuffle: one saved item at a time from a short random run.

use crate::cards::card_title;
use inkling_protocol::{ItemKind, LibraryCard, SpaceKind};
use inkling_rune_kit::{InklingTokens, empty_state, hairline, icons, kind_eyebrow};
use rune::{El, SurfaceFit, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, Menu, MenuItem};

use inkling_app_state::{CaptureTab, InklingApp, Route, picture_path};

/// The room the stage gives a picture.
const PICTURE_BOX: [f32; 2] = [528.0, 360.0];

/// As much of an item's words as its page shows.
const WORDS_LIMIT: usize = 1200;

/// Renders the Shuffle run.
#[must_use]
pub fn shuffle_view(s: &InklingApp, k: &Kit, layer: &mut Vec<El>) -> El {
    let total = s.shuffle.ids.len();
    if total == 0 {
        return empty_shuffle(k);
    }
    let at = s.library.shuffle_index;
    let page = col()
        .key("shuffle-root")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .items_center()
        .padding(32.0)
        .gap(20.0);
    if at >= total {
        return page.child(closing_card(total, k));
    }
    let stage = match s.shuffle_card() {
        Some(card) => stage_card(s, card, at, total, k),
        None => col()
            .key("shuffle-gone")
            .w(600.0)
            .padding(32.0)
            .child(text("This item was deleted.").font(k.ty.ui)),
    };
    page.child(stage).child(control_bar(s, k, layer))
}

fn empty_shuffle(k: &Kit) -> El {
    empty_state(
        &icons::SHUFFLE,
        "Nothing to shuffle yet",
        "Save a few notes, quotes, or articles and Shuffle will resurface them one at a time.",
        Some(
            Button::new("Add first item")
                .variant(ButtonVariant::Submit)
                .on_press(|app: &mut InklingApp| app.open_capture(CaptureTab::Note))
                .build(k)
                .key("shuffle-empty-add"),
        ),
        k,
    )
}

fn closing_card(total: usize, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    col()
        .key("shuffle-done-card")
        .w(600.0)
        .padding(48.0)
        .gap(20.0)
        .items_center()
        .radius(18.0)
        .fill(t.card.paper)
        .border(1.0, t.card.paper_edge)
        .child(
            text(format!("That’s {total}."))
                .font(inkling_rune_kit::sized(k.ty.body_medium, 26.0))
                .color(t.ink_strong),
        )
        .child(
            row()
                .gap(10.0)
                .child(
                    Button::new("Back to library")
                        .variant(ButtonVariant::Neutral)
                        .on_press(|app: &mut InklingApp| app.navigate(Route::Everything))
                        .build(k)
                        .key("shuffle-library-btn"),
                )
                .child(
                    Button::new("Shuffle again")
                        .variant(ButtonVariant::Submit)
                        .on_press(|app: &mut InklingApp| {
                            let space = app.shuffle.space.clone();
                            app.start_shuffle(space);
                        })
                        .build(k)
                        .key("shuffle-again-btn"),
                ),
        )
}

fn stage_card(s: &InklingApp, card: &LibraryCard, at: usize, total: usize, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let kind = ItemKind::parse_or_default(&card.kind);
    let source = card.source_label.as_deref().unwrap_or("Local library");
    let saved = saved_on(card.created_at).map_or_else(
        || source.to_owned(),
        |date| format!("{source} · Saved {date}"),
    );

    let mut stage = col()
        .key("shuffle-active-card")
        .w(600.0)
        .px(36.0)
        .pt(28.0)
        .pb(30.0)
        .gap(18.0)
        .radius(18.0)
        .fill(t.card.paper)
        .border(1.0, t.card.paper_edge)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(kind_eyebrow(kind, k))
                .child(
                    text(format!("{} of {total}", at + 1))
                        .font(inkling_rune_kit::sized(k.ty.mono, 11.0))
                        .color(t.faint),
                ),
        )
        .child(
            text(card_title(card))
                .font(inkling_rune_kit::sized(k.ty.body_medium, 26.0))
                .color(t.ink_strong)
                .wrap(),
        );

    let picture = picture_path(card);
    if let Some(thumbnail) = picture {
        stage = stage.child(whole_picture(s, card, thumbnail));
    }
    // A note, or an article with no picture, is its own words.
    let words = s
        .library
        .bodies
        .get(&card.id)
        .map(String::as_str)
        .filter(|words| {
            !words.trim().is_empty()
                && (matches!(kind, ItemKind::Note | ItemKind::Quote) || picture.is_none())
        })
        .or(card.description.as_deref())
        .filter(|words| !words.trim().is_empty());
    if let Some(words) = words {
        let mut shown: String = words.chars().take(WORDS_LIMIT).collect();
        if shown.len() < words.len() {
            shown.push('…');
        }
        stage = stage.child(
            text(shown)
                .font(inkling_rune_kit::sized(k.ty.ui, 14.5))
                .color(t.ink_soft)
                .wrap(),
        );
    }

    stage.child(hairline(k)).child(
        text(saved)
            .font(inkling_rune_kit::sized(k.ty.small, 12.0))
            .color(t.muted),
    )
}

/// The picture shown whole, never cropped or enlarged past its box.
fn whole_picture(s: &InklingApp, card: &LibraryCard, thumbnail: &str) -> El {
    let thumbnail = thumbnail.to_owned();
    // An image's own file is the picture; other kinds have only the one drawn for them.
    let path = match ItemKind::parse_or_default(&card.kind) {
        ItemKind::Image => card.local_asset_path.clone(),
        _ => None,
    }
    .unwrap_or_else(|| thumbnail.clone());

    let picture = s.pictures.opened(&path).map(|(pixels, [width, height])| {
        let scale = (PICTURE_BOX[0] / width.max(1.0))
            .min(PICTURE_BOX[1] / height.max(1.0))
            .min(1.0);
        el().key("shuffle-picture")
            .role("img")
            .label(card_title(card).to_owned())
            .w(width * scale)
            .h(height * scale)
            .radius(10.0)
            .pixels_fit(&pixels, SurfaceFit::Fill)
    });

    col()
        .key(format!("shuffle-picture-box-{path}"))
        .w_full()
        .min_h(PICTURE_BOX[1])
        .center()
        .on_visible(move |app: &mut InklingApp, visible, _| {
            if visible {
                app.pictures.open(&path, Some(&thumbnail));
            } else {
                app.pictures.close(&path);
            }
        })
        .children(picture)
}

/// The day something was saved, where the person is.
fn saved_on(millis: i64) -> Option<String> {
    use chrono::TimeZone as _;
    let at = chrono::Local.timestamp_millis_opt(millis).single()?;
    Some(at.format("%-d %b %Y").to_string())
}

fn control_bar(s: &InklingApp, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = k.ext::<InklingTokens>();
    let mut bar = row()
        .key("shuffle-controls")
        .items_center()
        .gap(6.0)
        .padding(4.0)
        .radius(10.0)
        .fill(t.surface)
        .border(1.0, t.border)
        .child(
            Button::new("Previous")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(|app: &mut InklingApp| app.step_shuffle(-1))
                .build(k)
                .key("shuffle-prev-btn"),
        );
    if let Some(card) = s.shuffle_card() {
        let open_id = card.id.clone();
        let restore_id = card.id.clone();
        bar = bar.child(
            Button::new("Open item")
                .variant(ButtonVariant::Submit)
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp| app.open_item(open_id.clone()))
                .build(k)
                .key("shuffle-open-btn"),
        );
        if card.archived {
            bar = bar.child(
                Button::new("Restore")
                    .variant(ButtonVariant::Neutral)
                    .control_size(ControlSize::Regular)
                    .on_press(move |app: &mut InklingApp| {
                        app.set_item_archived(&restore_id, false);
                    })
                    .build(k)
                    .key("shuffle-restore-btn"),
            );
        } else {
            bar = bar.children(pile_menu(s, &card.id, k, layer)).child(
                Button::new("Move to Trash")
                    .variant(ButtonVariant::Danger)
                    .control_size(ControlSize::Regular)
                    .on_press(InklingApp::trash_shuffle_card)
                    .build(k)
                    .key("shuffle-trash-btn"),
            );
        }
    }
    bar.child(
        Button::new("Next")
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Regular)
            .on_press(|app: &mut InklingApp| app.step_shuffle(1))
            .build(k)
            .key("shuffle-next-btn"),
    )
    .child(
        Button::new("Done")
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Regular)
            .on_press(InklingApp::finish_shuffle)
            .build(k)
            .key("shuffle-done-btn"),
    )
}

/// Files the item in a Pile, or takes it out; each row says which.
fn pile_menu(s: &InklingApp, item: &str, k: &Kit, layer: &mut Vec<El>) -> Option<El> {
    let piles: Vec<_> = s
        .library
        .spaces
        .iter()
        .filter(|space| space.kind == SpaceKind::Regular)
        .collect();
    if piles.is_empty() {
        return None;
    }
    let trigger = Button::new("Add to Pile")
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Regular)
        .on_press(|app: &mut InklingApp| app.pile_picker_open = !app.pile_picker_open)
        .build(k)
        .key("shuffle-pile-btn");
    let mut menu = Menu::new("shuffle-piles")
        .label("Add to Pile")
        .trigger(trigger)
        .open(s.pile_picker_open)
        .on_close(|app: &mut InklingApp| app.pile_picker_open = false);
    for pile in piles {
        let filed = s
            .library
            .space_members
            .get(&pile.id)
            .is_some_and(|members| members.contains(item));
        let verb = if filed { "Remove from" } else { "Add to" };
        let pile_id = pile.id.clone();
        let ids = vec![item.to_owned()];
        menu = menu.item(
            MenuItem::new(format!("{verb} {}", pile.name))
                .key(format!("shuffle-pile-{}", pile.id))
                .on_select(move |app: &mut InklingApp| {
                    app.pile_picker_open = false;
                    if filed {
                        app.remove_from_pile(&pile_id, &ids);
                    } else {
                        app.add_to_pile(&pile_id, &ids);
                    }
                }),
        );
    }
    Some(menu.build(k, layer))
}
