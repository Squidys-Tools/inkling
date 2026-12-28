//! Shuffle rediscovery deck: resurfaces one saved item at a time with calm editorial framing.

use inkling_protocol::ItemKind;
use inkling_rune_kit::{InklingTokens, empty_state, icons, kind_badge};
use rune::{El, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use inkling_app_state::{CaptureTab, InklingApp};

/// Renders the Shuffle rediscovery deck view.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn shuffle_view(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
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
    let title = card
        .title
        .clone()
        .unwrap_or_else(|| "Untitled item".to_owned());
    let desc = card.description.clone().unwrap_or_default();
    let open_id = card.id.clone();
    let trash_id = card.id.clone();

    let stage_card = col()
        .key("shuffle-active-card")
        .w(560.0)
        .padding(28.0)
        .gap(16.0)
        .radius(20.0)
        .fill(t.card.paper)
        .border(1.0, t.card.paper_edge)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(kind_badge(ItemKind::parse_or_default(&card.kind), k))
                .child(
                    text(format!("{} / {}", idx + 1, active.len()))
                        .font(inkling_rune_kit::sized(k.ty.mono, 11.5))
                        .color(t.muted),
                ),
        )
        .child(
            text(title)
                .font(inkling_rune_kit::sized(k.ty.body_medium, 22.0))
                .color(t.ink_strong)
                .wrap(),
        )
        .child(
            text(desc)
                .font(inkling_rune_kit::sized(k.ty.ui, 14.0))
                .color(t.ink_soft)
                .wrap(),
        )
        .child(
            text(
                card.source_label
                    .clone()
                    .unwrap_or_else(|| "Local library".to_owned()),
            )
            .font(inkling_rune_kit::sized(k.ty.small, 12.0))
            .color(t.muted),
        );

    let controls = row()
        .key("shuffle-controls")
        .items_center()
        .gap(10.0)
        .child(
            Button::new("Previous")
                .variant(ButtonVariant::Neutral)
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
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Regular)
                .on_press(|app: &mut InklingApp| app.step_shuffle(1))
                .build(k)
                .key("shuffle-next-btn"),
        );

    col()
        .key("shuffle-root")
        .w_full()
        .grow(1.0)
        .center()
        .padding(32.0)
        .gap(22.0)
        .child(stage_card)
        .child(controls)
}
