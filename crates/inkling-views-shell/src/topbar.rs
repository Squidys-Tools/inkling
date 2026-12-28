//! Workspace top bar: floating Search field with live Blot eyes, platform shortcut pill,
//! kind filter chips, card density stepper, theme toggle, and quick Add action.

use inkling_rune_kit::{InklingTokens, blot_eyes_el, icons, kbd_pill};
use rune::{El, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, TextInput};

use inkling_app_state::platform::format_shortcut;
use inkling_app_state::{CaptureTab, InklingApp, KindFilter, Route};

/// Renders the top command/search header bar inside the main framed pane.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn workspace_topbar_view(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let title = scope_title(s);
    let search_shortcut = format_shortcut(s.platform, "cmd+k");
    let query_active = s.search_focused || !s.search.text.is_empty();

    let search_leading = if query_active {
        blot_eyes_el(&s.mascot, s.clock_secs, 22.0, &t)
    } else {
        icon(&icons::SEARCH, 14.0).color(t.muted)
    };

    let search_field = row()
        .key("search-bar-pill")
        .items_center()
        .gap(8.0)
        .grow(1.0)
        .min_w(140.0)
        .max_w(360.0)
        .px(12.0)
        .py(5.0)
        .radius(999.0)
        .fill(t.surface)
        .border(1.0, if query_active { t.accent } else { t.border })
        .child(search_leading)
        .child(
            TextInput::new(&s.search)
                .label("Search library")
                .placeholder(format!("Search {title}…"))
                .plain()
                .width(None)
                .on_edit(|app: &mut InklingApp| {
                    app.search_focused = true;
                    &mut app.search
                })
                .build(k)
                .key("search-input")
                .grow(1.0)
                .min_w(60.0),
        )
        .child(if s.search.text.is_empty() {
            kbd_pill(search_shortcut, k)
        } else {
            IconButton::new(&icons::CLOSE)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .label("Clear search")
                .on_press(InklingApp::clear_search)
                .build(k)
                .key("search-clear-btn")
        });

    let theme_icon = if s.settings.theme.is_dark() {
        &icons::SUN
    } else {
        &icons::MOON
    };

    let controls = row()
        .items_center()
        .gap(6.0)
        .child(
            IconButton::new(theme_icon)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .label("Switch light or dark theme")
                .on_press(|app: &mut InklingApp| {
                    let next = app.settings.theme.with_dark(!app.settings.theme.is_dark());
                    app.set_theme(next);
                })
                .build(k)
                .key("topbar-theme-toggle"),
        )
        .child(
            Button::new("Add")
                .variant(ButtonVariant::Submit)
                .control_size(ControlSize::Regular)
                .on_press(|app: &mut InklingApp| app.open_capture(CaptureTab::Note))
                .build(k)
                .key("topbar-add-btn"),
        );

    let top_row = row()
        .key("workspace-topbar")
        .w_full()
        .items_center()
        .justify_between()
        .gap(12.0)
        .px(24.0)
        .py(12.0)
        .child(
            row()
                .items_center()
                .gap(10.0)
                .child(
                    text(title)
                        .font(inkling_rune_kit::sized(k.ty.body_medium, 17.0))
                        .color(t.ink_strong),
                )
                .child(
                    text(format!("{} items", s.current_visible_cards().len()))
                        .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                        .color(t.muted),
                ),
        )
        .child(search_field)
        .child(controls);

    let show_filters = matches!(s.route, Route::Everything | Route::Space(_) | Route::Trash);
    if !show_filters {
        return top_row;
    }

    let mut chips = row()
        .key("kind-filter-bar")
        .w_full()
        .items_center()
        .gap(6.0)
        .px(24.0)
        .py(0.0)
        .pb(10.0);

    for filter in KindFilter::ALL {
        let active = s.library.kind_filter == filter;
        chips = chips.child(
            row()
                .key(format!("filter-chip-{filter:?}"))
                .role("button")
                .label(format!("Filter by {}", filter.label()))
                .focusable(true)
                .px(10.0)
                .py(4.0)
                .radius(999.0)
                .fill(if active { t.accent_soft } else { t.sunken })
                .border(1.0, if active { t.accent } else { t.border })
                .on_press(move |app: &mut InklingApp| {
                    app.library.kind_filter = filter;
                })
                .child(
                    text(filter.label())
                        .font(if active {
                            inkling_rune_kit::sized(k.ty.small_medium, 11.5)
                        } else {
                            inkling_rune_kit::sized(k.ty.small, 11.5)
                        })
                        .color(if active { t.accent_strong } else { t.muted }),
                ),
        );
    }

    col()
        .w_full()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(top_row)
        .child(chips)
}

fn scope_title(s: &InklingApp) -> String {
    match &s.route {
        Route::Everything => "Everything".to_owned(),
        Route::Space(id) => s
            .library
            .space_by_id(id)
            .map_or_else(|| "Space".to_owned(), |sp| sp.name.clone()),
        Route::Shuffle => "Shuffle".to_owned(),
        Route::Trash => "Trash".to_owned(),
        Route::Item(_) => "Item".to_owned(),
        Route::Onboarding => "Welcome".to_owned(),
    }
}
