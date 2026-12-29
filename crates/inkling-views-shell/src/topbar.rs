//! Workspace top bar: route title and count, Search field with live Blot eyes and a
//! platform shortcut keycap, theme toggle, quick Add action, and underline kind tabs.

use inkling_rune_kit::{InklingTokens, blot_eyes_el, icons, kbd_pill};
use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, TextInput};

use inkling_app_state::platform::format_shortcut;
use inkling_app_state::{CaptureTab, CommandId, InklingApp, KindFilter, Route, matching_commands};

use crate::settings::choose_export_folder;

/// Renders the top command/search header bar inside the main framed pane.
#[must_use]
pub fn workspace_topbar_view(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let title = scope_title(s);

    let top_row = row()
        .key("workspace-topbar")
        .w_full()
        .items_center()
        .justify_between()
        .gap(16.0)
        .px(24.0)
        .pt(14.0)
        .pb(10.0)
        .child(
            row()
                .items_center()
                .gap(10.0)
                .child(
                    text(title.clone())
                        .font(inkling_rune_kit::sized(k.ty.body_medium, 18.0))
                        .color(t.ink_strong),
                )
                .child(
                    text(item_count_label(s.current_visible_cards().len()))
                        .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                        .color(t.muted),
                ),
        )
        .child(search_bar_field(s, &title, k))
        .child(topbar_actions(s, k));

    let command_panel = s
        .search
        .text
        .trim_start()
        .starts_with('>')
        .then(|| command_palette_panel(s, k));

    let show_filters = matches!(s.route, Route::Everything | Route::Space(_) | Route::Trash);
    if !show_filters {
        return if let Some(panel) = command_panel {
            col()
                .w_full()
                .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
                .child(top_row)
                .child(panel)
        } else {
            top_row
        };
    }

    let mut header = col()
        .w_full()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(top_row)
        .child(kind_filter_tabs(s, k));
    if let Some(panel) = command_panel {
        header = header.child(panel);
    }
    header
}

fn search_bar_field(s: &InklingApp, title: &str, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let search_shortcut = format_shortcut(s.platform, "cmd+k");
    let query_active = s.search_focused || !s.search.text.is_empty();
    let search_leading = if query_active {
        blot_eyes_el(&s.mascot, s.clock_secs, 22.0, &t)
    } else {
        icon(&icons::SEARCH, 14.0).color(t.muted)
    };

    row()
        .key("search-bar-pill")
        .on_focus_within_change(|app: &mut InklingApp, focused, _| {
            app.search_focused = focused;
            app.sync_mascot_mood();
        })
        .items_center()
        .gap(8.0)
        .grow(1.0)
        .min_w(110.0)
        .max_w(360.0)
        .min_h(32.0)
        .px(10.0)
        .py(3.0)
        .radius(8.0)
        .fill(if query_active { t.surface } else { t.sunken })
        .border(1.0, if query_active { t.focus_ring } else { t.border })
        .child(search_leading)
        .child(
            TextInput::new(&s.search)
                .label("Search library")
                .placeholder(format!("Search {title}…"))
                .plain()
                .width(None)
                .on_edit(|app: &mut InklingApp| &mut app.search)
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
                .on_press(|app: &mut InklingApp, tx: &mut rune::Tx| {
                    app.clear_search();
                    tx.blur();
                })
                .build(k)
                .key("search-clear-btn")
        })
}

fn topbar_actions(s: &InklingApp, k: &Kit) -> El {
    let theme_icon = if s.settings.theme.is_dark() {
        &icons::SUN
    } else {
        &icons::MOON
    };

    row()
        .items_center()
        .gap(8.0)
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
        )
}

fn command_palette_panel(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let cmds = matching_commands(&s.search.text);
    let mut list = col()
        .key("command-palette-list")
        .w_full()
        .px(24.0)
        .py(10.0)
        .gap(4.0)
        .fill(t.sunken)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border);
    if cmds.is_empty() {
        return list.child(
            text("No matching commands. Try “theme”, “note”, “pile”, or “backup”.")
                .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                .color(t.muted),
        );
    }
    for cmd in cmds {
        let cmd_id = cmd.id;
        let mut entry = row()
            .key(format!("command-item-{cmd_id:?}"))
            .role("button")
            .focusable(true)
            .w_full()
            .min_h(32.0)
            .items_center()
            .justify_between()
            .gap(12.0)
            .px(12.0)
            .py(6.0)
            .radius(8.0)
            .fill(t.surface)
            .border(1.0, t.border)
            .on_press(move |app: &mut InklingApp, tx: &mut Tx| {
                app.execute_command(cmd_id);
                if cmd_id == CommandId::ExportBackup {
                    choose_export_folder(tx);
                }
            })
            .child(
                row()
                    .items_center()
                    .gap(10.0)
                    .child(
                        text(cmd.category)
                            .font(inkling_rune_kit::sized(k.ty.mono, 10.0))
                            .color(t.faint),
                    )
                    .child(
                        text(cmd.label)
                            .font(inkling_rune_kit::sized(k.ty.ui_medium, 12.5))
                            .color(t.ink_strong),
                    ),
            );
        if let Some(shortcut) = cmd.shortcut {
            entry = entry.child(kbd_pill(format_shortcut(s.platform, shortcut), k));
        }
        list = list.child(entry);
    }
    list
}

fn kind_filter_tabs(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    // Underline tabs sit flush on the topbar's bottom hairline. Tab padding (10pt) is
    // subtracted from the bar's inset so the first label lines up with the title above.
    let mut tabs = row()
        .key("kind-filter-bar")
        .w_full()
        .items_center()
        .gap(4.0)
        .px(14.0);

    for filter in KindFilter::ALL {
        let active = s.library.kind_filter == filter;
        tabs = tabs.child(
            row()
                .key(format!("filter-chip-{filter:?}"))
                .role("button")
                .label(format!("Filter by {}", filter.label()))
                .focusable(true)
                .items_center()
                .min_h(30.0)
                .px(10.0)
                .pt(6.0)
                .pb(6.0)
                // Both states carry a 2pt bottom edge so switching tabs never shifts layout.
                .border_sides(
                    [0.0, 0.0, 2.0, 0.0],
                    if active {
                        t.accent
                    } else {
                        rune::Color::TRANSPARENT
                    },
                )
                .on_press(move |app: &mut InklingApp| {
                    app.set_kind_filter(filter);
                })
                .child(
                    text(filter.label())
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

fn item_count_label(n: usize) -> String {
    if n == 1 {
        "1 item".to_owned()
    } else {
        format!("{n} items")
    }
}

fn scope_title(s: &InklingApp) -> String {
    match &s.route {
        Route::Everything => "Everything".to_owned(),
        Route::Space(id) => s
            .library
            .space_by_id(id)
            .map_or_else(|| "Pile".to_owned(), |sp| sp.name.clone()),
        Route::Shuffle => "Shuffle".to_owned(),
        Route::Trash => "Trash".to_owned(),
        Route::Item(_) => "Item".to_owned(),
        Route::Onboarding => "Welcome".to_owned(),
    }
}
