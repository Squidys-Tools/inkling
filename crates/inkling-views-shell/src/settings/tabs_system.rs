//! Extension, AI & MCP, Updates, Open Source (BOM), and About Settings tabs.

use inkling_app_state::state::{AiApp, AiApps};
use inkling_app_state::{
    InklingApp, ToastNotice, UpdateChannel, UpdateNotice, UpdateOffer, UpdateStage,
};
use inkling_rune_kit::{
    BlotTone, InklingTokens, blot_figure_el, goo_progress_el, section_eyebrow, status_chip,
};
use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, TextInput};

use super::setting_toggle_row;

pub(super) fn extension_tab(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let connected = s.settings.extension_connected;
    let reachable = s.settings.receiver_port != 0;
    let (address, help) = if reachable {
        (
            format!("127.0.0.1:{}", s.settings.receiver_port),
            "To connect a browser, press Connect in the inkling extension.",
        )
    } else {
        (
            "No port free".to_owned(),
            "Ports 17872, 27872 and 37872 are all in use. Close what holds them, then restart inkling.",
        )
    };
    let status = if connected {
        status_chip("Connected", t.success_strong, t.success_soft, t.success, k)
    } else {
        status_chip("Not connected", t.muted, t.surface, t.border, k)
    };
    let mut panel = col()
        .w_full()
        .padding(16.0)
        .gap(8.0)
        .radius(12.0)
        .fill(t.sunken)
        .border(1.0, t.border)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    text(address)
                        .font(inkling_rune_kit::sized(k.ty.mono, 12.5))
                        .color(t.ink_strong),
                )
                .child(status),
        )
        .child(
            text(help)
                .font(inkling_rune_kit::sized(k.ty.small, 11.5))
                .color(t.muted),
        );
    if connected {
        panel = panel.child(
            row().child(
                Button::new("Disconnect browsers")
                    .variant(ButtonVariant::Neutral)
                    .control_size(ControlSize::Regular)
                    .on_press(InklingApp::disconnect_browsers)
                    .build(k)
                    .key("extension-disconnect-btn"),
            ),
        );
    }
    col()
        .w_full()
        .gap(14.0)
        .child(section_eyebrow("Browser Extension", k))
        .child(panel)
}

pub(super) fn ai_mcp_tab(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let mut tab = col()
        .w_full()
        .gap(14.0)
        .child(section_eyebrow("Local MCP Server", k))
        .child(setting_toggle_row(
            "setting-mcp-enabled",
            "Enable local MCP endpoint",
            "Expose the loopback Model Context Protocol endpoint for local AI clients.",
            s.settings.mcp_enabled,
            InklingApp::toggle_mcp_enabled,
            k,
        ))
        .child(setting_toggle_row(
            "setting-agent-read",
            "Allow AI agents to read library",
            "Let connected MCP clients search, list Piles and Trails, and read saved items.",
            s.settings.agent_read_enabled,
            InklingApp::toggle_agent_read,
            k,
        ))
        .child(setting_toggle_row(
            "setting-agent-save",
            "Allow AI agents to save items",
            "Let connected MCP clients capture new notes, quotes, and web links.",
            s.settings.agent_save_enabled,
            InklingApp::toggle_agent_save,
            k,
        ))
        .child(
            col()
                .w_full()
                .padding(14.0)
                .gap(4.0)
                .radius(10.0)
                .fill(t.sunken)
                .border(1.0, t.border)
                .child(
                    text("Endpoint")
                        .font(inkling_rune_kit::sized(k.ty.small, 11.0))
                        .color(t.faint),
                )
                .child(
                    text(s.settings.mcp_endpoint.clone())
                        .font(inkling_rune_kit::sized(k.ty.mono, 12.0))
                        .color(t.ink),
                ),
        );
    if let Some(apps) = &s.settings.ai_apps {
        tab = tab.child(apps_box(apps, s.settings.removing_ai, k));
    }
    if !s.settings.mcp_config.is_empty() {
        tab = tab.child(connect_box(s, k));
    }
    tab
}

/// The AI apps inkling can add itself to, each with its own button.
fn apps_box(apps: &AiApps, removing: Option<AiApp>, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let mut list = col()
        .key("setting-ai-apps")
        .w_full()
        .padding(14.0)
        .gap(8.0)
        .radius(10.0)
        .fill(t.sunken)
        .border(1.0, t.border);
    for app in AiApp::ALL {
        let on = apps.connected.contains(&app);
        if on && removing == Some(app) {
            list = list.child(remove_question(app, k));
            continue;
        }
        list = list.child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(12.0)
                .child(
                    text(app.name())
                        .font(inkling_rune_kit::sized(k.ty.ui, 13.0))
                        .color(t.ink),
                )
                .child(
                    Button::new(if on { "Remove" } else { "Connect" })
                        .variant(if on {
                            ButtonVariant::Ghost
                        } else {
                            ButtonVariant::Neutral
                        })
                        .control_size(ControlSize::Regular)
                        .on_press(move |state: &mut InklingApp| {
                            if on {
                                state.settings.removing_ai = Some(app);
                            } else {
                                state.set_ai_app(app, true);
                            }
                        })
                        .build(k)
                        .key(format!("setting-ai-{}", app.key())),
                ),
        );
    }
    if let Some(command) = apps.command.clone() {
        let copied = command.clone();
        list = list
            .child(
                text(command)
                    .font(inkling_rune_kit::sized(k.ty.mono, 11.5))
                    .color(t.muted)
                    .wrap()
                    .selectable(true),
            )
            .child(
                row().w_full().justify_end().child(
                    Button::new("Copy command")
                        .variant(ButtonVariant::Neutral)
                        .control_size(ControlSize::Regular)
                        .on_press(move |state: &mut InklingApp, tx: &mut Tx| {
                            tx.copy(copied.clone());
                            state.toast = Some(ToastNotice::info("Command copied"));
                        })
                        .build(k)
                        .key("setting-ai-copy-command"),
                ),
            );
    }
    list
}

/// Asks before inkling is taken out of an AI app, in place of that app's row.
fn remove_question(app: AiApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let name = app.name();
    col()
        .key(format!("setting-ai-{}-question", app.key()))
        .w_full()
        .gap(8.0)
        .child(
            text(format!(
                "Remove inkling from {name}? It won’t be able to search or save to your library."
            ))
            .font(inkling_rune_kit::sized(k.ty.ui, 13.0))
            .color(t.ink)
            .wrap(),
        )
        .child(
            row()
                .w_full()
                .justify_end()
                .items_center()
                .gap(8.0)
                .child(
                    Button::new("Cancel")
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Regular)
                        .on_press(|state: &mut InklingApp| state.settings.removing_ai = None)
                        .build(k)
                        .key("setting-ai-keep"),
                )
                .child(
                    Button::new("Remove")
                        .variant(ButtonVariant::Danger)
                        .control_size(ControlSize::Regular)
                        .on_press(move |state: &mut InklingApp| state.set_ai_app(app, false))
                        .build(k)
                        .key("setting-ai-remove"),
                ),
        )
}

/// The settings that let another app start inkling's MCP server, ready to copy.
fn connect_box(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let config = s.settings.mcp_config.clone();
    col()
        .key("setting-mcp-connect")
        .w_full()
        .padding(14.0)
        .gap(10.0)
        .radius(10.0)
        .fill(t.sunken)
        .border(1.0, t.border)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(12.0)
                .child(
                    text("Any other app: add this to its MCP settings.")
                        .font(inkling_rune_kit::sized(k.ty.ui, 13.0))
                        .color(t.ink_soft)
                        .wrap()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(
                    Button::new("Copy config")
                        .variant(ButtonVariant::Neutral)
                        .control_size(ControlSize::Regular)
                        .on_press(move |app: &mut InklingApp, tx: &mut Tx| {
                            tx.copy(config.clone());
                            app.toast = Some(ToastNotice::info("Config copied"));
                        })
                        .build(k)
                        .key("setting-mcp-copy"),
                ),
        )
        .child(
            text(s.settings.mcp_config.clone())
                .font(inkling_rune_kit::sized(k.ty.mono, 11.5))
                .color(t.muted)
                .wrap()
                .selectable(true),
        )
}

/// What the updater last reported, what can be done about it, and a download's progress.
fn update_status_box(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let update = s.settings.update.as_ref();
    let offer = update.and_then(UpdateNotice::offer).map(|offer| {
        let label = match offer {
            UpdateOffer::Download { .. } => "Download",
            UpdateOffer::Install { .. } => "Restart to update",
        };
        Button::new(label)
            .variant(ButtonVariant::Submit)
            .control_size(ControlSize::Regular)
            .on_press(InklingApp::take_update_offer)
            .build(k)
            .key("settings-update-action-btn")
    });
    let percent = update.and_then(|update| match update.stage {
        UpdateStage::Downloading { percent } => Some(percent),
        _ => None,
    });
    let mut actions = row().items_center().gap(8.0);
    if let Some(offer) = offer {
        actions = actions.child(offer);
    }
    if percent.is_some_and(|percent| percent < 100) {
        actions = actions.child(
            Button::new("Cancel download")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Regular)
                .on_press(InklingApp::cancel_update)
                .build(k)
                .key("settings-update-cancel-btn"),
        );
    }
    actions = actions.child(
        Button::new("Check now")
            .variant(ButtonVariant::Neutral)
            .control_size(ControlSize::Regular)
            .on_press(InklingApp::check_for_updates)
            .build(k)
            .key("settings-check-updates-btn"),
    );

    let mut status = col()
        .w_full()
        .padding(14.0)
        .gap(10.0)
        .radius(12.0)
        .fill(t.sunken)
        .border(1.0, t.border)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(12.0)
                .child(
                    text(s.settings.update_status.clone())
                        .font(inkling_rune_kit::sized(k.ty.ui, 13.0))
                        .color(t.ink_soft)
                        .wrap()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(actions),
        );
    if let Some(percent) = percent {
        status = status.child(goo_progress_el(
            360.0,
            14.0,
            s.clock_secs,
            f64::from(percent) / 100.0,
            t.accent,
        ));
    }
    if let Some(ref version) = s.settings.update_missed {
        status = status.child(
            text(format!(
                "The previous installation of inkling {version} did not apply. Try the update here or install it by hand."
            ))
            .font(inkling_rune_kit::sized(k.ty.small, 12.0))
            .color(t.danger)
            .wrap()
            .w_full(),
        );
    }
    status
}

pub(super) fn updates_tab(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let mut channels = row()
        .w(240.0)
        .items_center()
        .gap(2.0)
        .padding(3.0)
        .radius(10.0)
        .fill(t.sunken)
        .border(1.0, t.border);
    for ch in [UpdateChannel::Stable, UpdateChannel::Beta] {
        let active = s.settings.update_channel == ch;
        channels = channels.child(
            row()
                .key(format!("update-channel-{ch:?}"))
                .role("radio")
                .label(ch.label())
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
                .on_press(move |app: &mut InklingApp| app.set_update_channel(ch))
                .child(
                    text(ch.label())
                        .font(if active {
                            inkling_rune_kit::sized(k.ty.small_medium, 12.5)
                        } else {
                            inkling_rune_kit::sized(k.ty.small, 12.5)
                        })
                        .color(if active { t.ink_strong } else { t.muted }),
                ),
        );
    }

    col()
        .w_full()
        .gap(14.0)
        .child(section_eyebrow("Software Updates", k))
        .child(channels)
        .child(update_status_box(s, k))
        .child(setting_toggle_row(
            "setting-automatic-updates",
            "Automatic updates",
            "Download new versions as they come and install them when inkling quits.",
            s.settings.automatic_updates,
            InklingApp::toggle_automatic_updates,
            k,
        ))
}

pub(super) fn open_source_tab(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let bom = inkling_app_state::workspace_bom();
    let query = s.bom_search.text.trim().to_ascii_lowercase();
    let summary_chips = bom_summary_chips(bom.components.len(), bom.license_summary.iter(), k);

    let mut matched = 0_usize;
    let mut list = col().key("bom-component-list").w_full().gap(4.0);
    for comp in &bom.components {
        if !query.is_empty()
            && !comp.name.to_ascii_lowercase().contains(&query)
            && !comp.license.to_ascii_lowercase().contains(&query)
            && !comp.version.to_ascii_lowercase().contains(&query)
            && !comp.purl.to_ascii_lowercase().contains(&query)
        {
            continue;
        }
        matched += 1;
        if matched <= 60 {
            list = list.child(bom_component_row(
                &comp.name,
                &comp.version,
                &comp.purl,
                &comp.license,
                k,
            ));
        }
    }

    if matched == 0 {
        list = list.child(
            text("No open source components match that filter.")
                .key("bom-empty-match")
                .font(inkling_rune_kit::sized(k.ty.small, 12.5))
                .color(t.muted),
        );
    } else if matched > 60 {
        list = list.child(
            text(format!(
                "Showing 60 of {matched} matching packages — narrow the filter to inspect more."
            ))
            .key("bom-truncated-note")
            .font(inkling_rune_kit::sized(k.ty.small, 11.5))
            .color(t.muted),
        );
    }

    col()
        .w_full()
        .gap(12.0)
        .child(section_eyebrow("Open Source Licenses", k))
        .child(summary_chips)
        .child(
            TextInput::new(&s.bom_search)
                .label("Filter open source components")
                .placeholder("Filter by crate name, version, or SPDX license…")
                .width(Some(460.0))
                .on_edit(|app: &mut InklingApp| &mut app.bom_search)
                .build(k)
                .key("bom-search-input"),
        )
        .child(list)
}

fn bom_summary_chips<'a>(
    total_packages: usize,
    licenses: impl Iterator<Item = (&'a String, &'a usize)>,
    k: &Kit,
) -> El {
    let t = k.ext::<InklingTokens>();
    let mut summary_chips = row().items_center().gap(6.0);
    summary_chips = summary_chips.child(status_chip(
        format!("{total_packages} packages"),
        t.accent_strong,
        t.accent_soft,
        t.accent,
        k,
    ));
    let mut top_licenses: Vec<(&String, &usize)> = licenses.collect();
    top_licenses.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    for (license, count) in top_licenses.into_iter().take(3) {
        summary_chips = summary_chips.child(status_chip(
            format!("{license} ({count})"),
            t.ink_soft,
            t.sunken,
            t.border,
            k,
        ));
    }
    summary_chips
}

fn bom_component_row(name: &str, version: &str, purl: &str, license: &str, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    row()
        .key(format!("bom-{name}-{version}"))
        .w_full()
        .items_center()
        .justify_between()
        .gap(12.0)
        .px(14.0)
        .py(10.0)
        .radius(10.0)
        .fill(t.sunken)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(format!("{name} v{version}"))
                        .font(inkling_rune_kit::sized(k.ty.ui_medium, 12.5))
                        .color(t.ink_strong),
                )
                .child(
                    text(purl)
                        .font(inkling_rune_kit::sized(k.ty.mono, 10.5))
                        .color(t.muted),
                ),
        )
        .child(
            text(license)
                .font(inkling_rune_kit::sized(k.ty.mono, 11.0))
                .color(t.ink_soft),
        )
}

pub(super) fn about_tab(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    col()
        .w_full()
        .items_center()
        .pt(16.0)
        .gap(14.0)
        .child(blot_figure_el(
            &s.mascot,
            s.clock_secs,
            68.0,
            &t,
            BlotTone::Theme,
        ))
        .child(
            text("Inkling")
                .font(inkling_rune_kit::sized(k.ty.body_medium, 22.0))
                .color(t.ink_strong),
        )
        .child(
            text(format!(
                "Version {} · Local-first personal library",
                env!("CARGO_PKG_VERSION")
            ))
            .font(inkling_rune_kit::sized(k.ty.small, 12.5))
            .color(t.muted),
        )
        .child(
            text(
                "Your personal library for articles, notes, quotes, books, and files. MIT License.",
            )
            .font(inkling_rune_kit::sized(k.ty.ui, 13.0))
            .color(t.ink_soft)
            .wrap(),
        )
}
