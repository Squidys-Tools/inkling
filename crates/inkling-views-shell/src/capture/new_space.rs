//! Create New Space modal dialog supporting both Regular and Smart Spaces.

use inkling_app_state::{InklingApp, kind_name};
use inkling_protocol::{ItemKind, SpaceColor, SpaceKind};
use inkling_rune_kit::{InklingTokens, icons, section_eyebrow, space_dot};
use rune::{El, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, TextInput};

/// Renders the Create New Space modal dialog (supports Regular and Smart Spaces).
#[must_use]
pub fn new_space_modal_view(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let kind = kind_name(s.new_space.kind);

    let kind_toggle = row()
        .w_full()
        .items_center()
        .gap(2.0)
        .padding(3.0)
        .radius(10.0)
        .fill(t.sunken)
        .border(1.0, t.border)
        .child(space_kind_chip(
            "Pile",
            SpaceKind::Regular,
            s.new_space.kind,
            k,
        ))
        .child(space_kind_chip(
            "Trail",
            SpaceKind::Smart,
            s.new_space.kind,
            k,
        ));

    let mut card = col()
        .key("new-space-modal")
        .w(460.0)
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
                    text(format!("New {kind}"))
                        .font(inkling_rune_kit::sized(k.ty.body_medium, 17.0))
                        .color(t.ink_strong),
                )
                .child(
                    IconButton::new(&icons::CLOSE)
                        .variant(IconButtonVariant::GhostMuted)
                        .control_size(ControlSize::Regular)
                        .label("Close new space dialog")
                        .on_press(InklingApp::close_modal)
                        .build(k)
                        .key("new-space-close-btn"),
                ),
        )
        .child(
            TextInput::new(&s.new_space.name)
                .label(format!("{kind} name"))
                .placeholder("e.g. Architecture, Essays, Bookmarks")
                .width(Some(410.0))
                .on_edit(|app: &mut InklingApp| &mut app.new_space.name)
                .build(k)
                .key("new-space-name-input"),
        )
        .child(
            col()
                .gap(8.0)
                .child(section_eyebrow("Color", k))
                .child(space_color_swatches(s.new_space.color, k)),
        )
        .child(
            col()
                .gap(8.0)
                .child(section_eyebrow("Type", k))
                .child(kind_toggle),
        );

    if s.new_space.kind == SpaceKind::Smart {
        card = card.child(smart_space_filter_fields(s, k));
    } else if !s.new_space.smart_text.text.trim().is_empty() {
        card = card.child(
            text("A Pile holds what you put in it, so the search won’t be saved.")
                .key("new-space-search-note")
                .font(inkling_rune_kit::sized(k.ty.small_medium, 12.0))
                .color(t.muted),
        );
    }

    if let Some(ref err) = s.new_space.validation_error {
        card = card.child(
            text(err)
                .key("new-space-validation-error")
                .font(inkling_rune_kit::sized(k.ty.small_medium, 12.0))
                .color(t.danger),
        );
    }

    card.child(new_space_footer(kind, k))
}

fn space_color_swatches(selected: SpaceColor, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let mut swatches = row().items_center().gap(10.0);
    for color in SpaceColor::ALL {
        let active = selected == color;
        swatches = swatches.child(
            row()
                .key(format!("space-color-{color:?}"))
                .role("radio")
                .label(format!("Color {}", color.as_str()))
                .checked(active)
                .focusable(true)
                .size(30.0, 30.0)
                .radius(15.0)
                .center()
                .border(
                    2.0,
                    if active {
                        t.ink_strong
                    } else {
                        rune::Color::TRANSPARENT
                    },
                )
                .on_press(move |app: &mut InklingApp| app.new_space.color = color)
                .child(space_dot(color, 18.0, k)),
        );
    }
    swatches
}

fn smart_space_filter_fields(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let smart_chip = |label: &'static str, opt: Option<ItemKind>| {
        let active = s.new_space.smart_kind == opt;
        row()
            .key(format!("smart-kind-{label}"))
            .role("button")
            .label(format!("Match {label}"))
            .focusable(true)
            .h(28.0)
            .px(11.0)
            .center()
            .radius(999.0)
            .fill(if active { t.accent_soft } else { t.sunken })
            .border(1.0, if active { t.accent } else { t.border })
            .on_press(move |app: &mut InklingApp| app.new_space.smart_kind = opt)
            .child(
                text(label)
                    .font(inkling_rune_kit::sized(k.ty.small_medium, 11.5))
                    .color(if active { t.accent_strong } else { t.muted }),
            )
    };

    let kind_row_top = row()
        .items_center()
        .gap(6.0)
        .child(smart_chip("Any", None))
        .child(smart_chip("Article", Some(ItemKind::Article)))
        .child(smart_chip("Note", Some(ItemKind::Note)))
        .child(smart_chip("Quote", Some(ItemKind::Quote)))
        .child(smart_chip("Image", Some(ItemKind::Image)));
    let kind_row_bottom = row()
        .items_center()
        .gap(6.0)
        .child(smart_chip("PDF", Some(ItemKind::Pdf)))
        .child(smart_chip("Book", Some(ItemKind::Book)))
        .child(smart_chip("Video", Some(ItemKind::Video)))
        .child(smart_chip("File", Some(ItemKind::File)));

    col()
        .key("new-space-smart-fields")
        .w_full()
        .gap(10.0)
        .child(
            TextInput::new(&s.new_space.smart_text)
                .label("Trail filter query")
                .placeholder("Matches keyword (optional)")
                .width(Some(410.0))
                .on_edit(|app: &mut InklingApp| &mut app.new_space.smart_text)
                .build(k)
                .key("new-space-smart-text"),
        )
        .child(kind_row_top)
        .child(kind_row_bottom)
}

fn new_space_footer(kind: &str, k: &Kit) -> El {
    row()
        .key("new-space-footer")
        .w_full()
        .items_center()
        .justify_end()
        .gap(8.0)
        .pt(4.0)
        .child(el().grow(1.0))
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(InklingApp::close_modal)
                .build(k)
                .key("new-space-cancel-btn"),
        )
        .child(
            Button::new(format!("Create {kind}"))
                .variant(ButtonVariant::Submit)
                .control_size(ControlSize::Regular)
                .on_press(InklingApp::submit_new_space)
                .build(k)
                .key("new-space-submit-btn"),
        )
}

fn space_kind_chip(label: &'static str, kind: SpaceKind, active_kind: SpaceKind, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let active = kind == active_kind;
    row()
        .key(format!("space-kind-{kind:?}"))
        .role("radio")
        .label(label)
        .checked(active)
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
        .on_press(move |app: &mut InklingApp| app.new_space.kind = kind)
        .child(
            text(label)
                .font(if active {
                    inkling_rune_kit::sized(k.ty.small_medium, 12.5)
                } else {
                    inkling_rune_kit::sized(k.ty.small, 12.5)
                })
                .color(if active { t.ink_strong } else { t.muted }),
        )
}
