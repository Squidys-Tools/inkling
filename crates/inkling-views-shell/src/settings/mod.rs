//! Full Settings sheet across 8 tabs: General, Appearance, Library, Extension,
//! AI & MCP, Updates, Open Source (BOM), and About.

mod tabs_system;
mod tabs_workspace;

pub(crate) use tabs_workspace::{choose_bookmarks_file, choose_export_folder};

use inkling_app_state::{InklingApp, SettingsTab};
use inkling_rune_kit::{InklingTokens, icons};
use rune::{El, col, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit, Switch};

/// Renders the Settings modal sheet on `active_tab`.
#[must_use]
pub fn settings_modal_view(s: &InklingApp, active_tab: SettingsTab, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let nav = settings_nav_column(active_tab, k);
    let content = settings_tab_content(s, active_tab, k);

    col()
        .key("settings-modal")
        .w(780.0)
        .h(560.0)
        .radius(18.0)
        .fill(t.surface)
        .border(1.0, t.border_strong)
        .clip_rounded(18.0)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .px(24.0)
                .py(12.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
                .child(
                    text("Settings")
                        .font(inkling_rune_kit::sized(k.ty.body_medium, 17.0))
                        .color(t.ink_strong),
                )
                .child(
                    IconButton::new(&icons::CLOSE)
                        .variant(IconButtonVariant::GhostMuted)
                        .control_size(ControlSize::Regular)
                        .label("Close settings")
                        .on_press(InklingApp::close_modal)
                        .build(k)
                        .key("settings-close-btn"),
                ),
        )
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(
                    col()
                        .w(212.0)
                        .h_full()
                        .padding(12.0)
                        .fill(t.sunken)
                        .border_sides([0.0, 1.0, 0.0, 0.0], t.border)
                        .child(nav),
                )
                .child(
                    col()
                        .key("settings-content-scroll")
                        .grow(1.0)
                        .min_h(0.0)
                        .h_full()
                        .scroll(rune::ScrollSpec::default())
                        .padding(28.0)
                        // Trailing spacer inside the scroll so the last row never meets the sheet edge.
                        .child(
                            col()
                                .w_full()
                                .pb(28.0)
                                .child(content.key(format!("settings-pane-{active_tab:?}"))),
                        ),
                ),
        )
}

fn settings_nav_column(active_tab: SettingsTab, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let mut nav = col().key("settings-nav").w(188.0).h_full().gap(2.0);
    for tab in SettingsTab::ALL {
        let active = tab == active_tab;
        nav = nav.child(
            row()
                .key(format!("settings-tab-{tab:?}"))
                .role("tab")
                .label(tab.label())
                .a11y_selected(active)
                .focusable(true)
                .w_full()
                .h(32.0)
                .items_center()
                .px(12.0)
                .radius(8.0)
                .fill(if active {
                    t.hover
                } else {
                    rune::Color::TRANSPARENT
                })
                .on_press(move |app: &mut InklingApp| app.open_settings(tab))
                .child(
                    text(tab.label())
                        .font(if active {
                            inkling_rune_kit::sized(k.ty.ui_medium, 13.0)
                        } else {
                            inkling_rune_kit::sized(k.ty.ui, 13.0)
                        })
                        .color(if active { t.ink_strong } else { t.ink_soft }),
                ),
        );
    }
    nav
}

fn settings_tab_content(s: &InklingApp, active_tab: SettingsTab, k: &Kit) -> El {
    match active_tab {
        SettingsTab::General => tabs_workspace::general_tab(s, k),
        SettingsTab::Appearance => tabs_workspace::appearance_tab(s, k),
        SettingsTab::Library => tabs_workspace::library_tab(s, k),
        SettingsTab::Extension => tabs_system::extension_tab(s, k),
        SettingsTab::AiMcp => tabs_system::ai_mcp_tab(s, k),
        SettingsTab::Updates => tabs_system::updates_tab(s, k),
        SettingsTab::OpenSource => tabs_system::open_source_tab(s, k),
        SettingsTab::About => tabs_system::about_tab(s, k),
    }
}

pub(super) fn setting_toggle_row(
    key: &'static str,
    title: &'static str,
    subtitle: &'static str,
    value: bool,
    on_toggle: fn(&mut InklingApp),
    k: &Kit,
) -> El {
    let t = k.ext::<InklingTokens>();
    row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(16.0)
        .px(16.0)
        .py(14.0)
        .radius(12.0)
        .fill(t.sunken)
        .border(1.0, t.border)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(
                    text(title)
                        .font(inkling_rune_kit::sized(k.ty.ui_medium, 13.5))
                        .color(t.ink_strong),
                )
                .child(
                    text(subtitle)
                        .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                        .color(t.muted)
                        .wrap(),
                ),
        )
        .child(
            Switch::new(value)
                .label(title)
                .hide_label()
                .track_on_color(t.accent)
                .on_toggle(on_toggle)
                .build(k)
                .key(key),
        )
}
