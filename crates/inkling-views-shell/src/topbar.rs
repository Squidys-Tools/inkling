//! Workspace top bar: centered floating glass search pill (`Everything` / Pile name)
//! matching Inkling's calm minimal chrome, expanding cleanly when searching or running `>` commands.

use inkling_rune_kit::{InklingTokens, blot_eyes_el, icons, kbd_pill};
use rune::{El, Tx, col, icon, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit, TextInput};

use inkling_app_state::platform::format_shortcut;
use inkling_app_state::{CommandId, InklingApp, KindFilter, Route, matching_commands};

use crate::settings::choose_export_folder;

/// Renders the centered floating glass search pill at the top of the workspace canvas.
#[must_use]
pub fn workspace_topbar_view(s: &InklingApp, k: &Kit) -> El {
    let title = scope_title(s);
    let query_active = s.search_focused || !s.search.text.is_empty();
    let show_filters = matches!(s.route, Route::Everything | Route::Space(_) | Route::Trash)
        && (query_active || s.library.kind_filter != KindFilter::All);
    let command_panel = s
        .search
        .text
        .trim_start()
        .starts_with('>')
        .then(|| command_palette_panel(s, k));

    let top_row = row()
        .key("workspace-topbar")
        .w_full()
        .items_center()
        .justify_center()
        .px(24.0)
        .pt(12.0)
        .pb(if show_filters || command_panel.is_some() {
            8.0
        } else {
            4.0
        })
        .child(search_bar_field(s, &title, query_active, k));

    let mut header = col().key("workspace-topbar-root").w_full().child(top_row);
    if show_filters && command_panel.is_none() {
        header = header.child(kind_filter_pills(s, k));
    }
    if let Some(panel) = command_panel {
        header = header.child(panel);
    }
    header
}

fn search_bar_field(s: &InklingApp, title: &str, query_active: bool, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let search_leading = if query_active {
        blot_eyes_el(&s.mascot, s.clock_secs, 20.0, &t)
    } else {
        icon(&icons::SEARCH, 13.5).color(t.muted)
    };

    let pill = row()
        .key("search-bar-pill")
        .on_focus_within_change(|app: &mut InklingApp, focused, _| {
            app.search_focused = focused;
            app.sync_mascot_mood();
        })
        .items_center()
        .gap(8.0)
        .px(14.0)
        .py(6.0)
        .radius(999.0)
        .fill(if query_active {
            t.surface
        } else {
            t.glass_thin
        })
        .border(1.0, if query_active { t.accent } else { t.glass_edge })
        .child(search_leading)
        .child(
            TextInput::new(&s.search)
                .label("Search library")
                .placeholder(if query_active {
                    format!("Search {title}…")
                } else {
                    title.to_owned()
                })
                .plain()
                .width(None)
                .on_edit(|app: &mut InklingApp| &mut app.search)
                .build(k)
                .key("search-input")
                .grow(1.0)
                .min_w(if query_active { 240.0 } else { 84.0 }),
        );

    let sized_pill = if query_active {
        pill.w(420.0)
    } else {
        pill.min_w(140.0).max_w(220.0)
    };

    if s.search.text.is_empty() {
        sized_pill
    } else {
        sized_pill.child(
            IconButton::new(&icons::CLOSE)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .label("Clear search")
                .on_press(|app: &mut InklingApp, tx: &mut rune::Tx| {
                    app.clear_search();
                    tx.blur();
                })
                .build(k)
                .key("search-clear-btn"),
        )
    }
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
        .border_sides([1.0, 0.0, 1.0, 0.0], t.border);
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

fn kind_filter_pills(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let mut chips = row()
        .key("kind-filter-bar")
        .w_full()
        .items_center()
        .justify_center()
        .gap(6.0)
        .px(24.0)
        .pb(8.0);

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
                .fill(if active { t.accent_soft } else { t.glass_thin })
                .border(1.0, if active { t.accent } else { t.glass_edge })
                .on_press(move |app: &mut InklingApp| {
                    app.set_kind_filter(filter);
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
    chips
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
