//! Shuffle rediscovery deck: resurfaces one saved item at a time with calm editorial framing.

use inkling_protocol::ItemKind;
use inkling_rune_kit::{InklingTokens, empty_state, hairline, icons, kind_eyebrow};
use rune::{El, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use inkling_app_state::{CaptureTab, InklingApp};

/// Renders the Shuffle rediscovery deck view.
#[must_use]
pub fn shuffle_view(s: &InklingApp, k: &Kit) -> El {
    let active: Vec<_> = s.library.cards.iter().filter(|c| !c.archived).collect();
    if active.is_empty() {
        return empty_state(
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
        );
    }

    let idx = s.library.shuffle_index % active.len();
    let card = active[idx];

    col()
        .key("shuffle-root")
        .w_full()
        .grow(1.0)
        .center()
        .padding(40.0)
        .gap(20.0)
        .child(shuffle_stage_card(card, idx, active.len(), k))
        .child(shuffle_control_bar(&card.id, k))
}

fn shuffle_stage_card(
    card: &inkling_protocol::LibraryCard,
    idx: usize,
    total: usize,
    k: &Kit,
) -> El {
    let t = k.ext::<InklingTokens>();
    let title = card.title.as_deref().unwrap_or("Untitled item");
    let source = card.source_label.as_deref().unwrap_or("Local library");

    let mut stage_card = col()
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
                .child(kind_eyebrow(ItemKind::parse_or_default(&card.kind), k))
                .child(
                    text(format!("{} / {}", idx + 1, total))
                        .font(inkling_rune_kit::sized(k.ty.mono, 11.0))
                        .color(t.faint),
                ),
        )
        .child(
            text(title)
                .font(inkling_rune_kit::sized(k.ty.body_medium, 26.0))
                .color(t.ink_strong)
                .wrap(),
        );

    if let Some(desc) = card.description.as_deref().filter(|d| !d.trim().is_empty()) {
        stage_card = stage_card.child(
            text(desc)
                .font(inkling_rune_kit::sized(k.ty.ui, 14.5))
                .color(t.ink_soft)
                .wrap(),
        );
    }

    stage_card.child(hairline(k)).child(
        text(source)
            .font(inkling_rune_kit::sized(k.ty.small, 12.0))
            .color(t.muted),
    )
}

fn shuffle_control_bar(card_id: &str, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let open_id = card_id.to_owned();
    let trash_id = card_id.to_owned();

    row()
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
        )
        .child(
            Button::new("Open item")
                .variant(ButtonVariant::Submit)
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp| app.open_item(open_id.clone()))
                .build(k)
                .key("shuffle-open-btn"),
        )
        .child(
            Button::new("Trash")
                .variant(ButtonVariant::Danger)
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp| {
                    app.set_item_archived(&trash_id, true);
                })
                .build(k)
                .key("shuffle-trash-btn"),
        )
        .child(
            Button::new("Next")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(|app: &mut InklingApp| app.step_shuffle(1))
                .build(k)
                .key("shuffle-next-btn"),
        )
}
