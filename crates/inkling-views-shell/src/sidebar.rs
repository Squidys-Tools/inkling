//! Inkling workspace sidebar: Blot masthead with quick add, core navigation,
//! Piles and Trails (colored dots, tabular counts), and a hairline-separated
//! Trash/Settings footer.

use inkling_protocol::{Space, SpaceKind};
use inkling_rune_kit::{InklingTokens, goo_progress_el, icons, space_tile};
use rune::{DragPayload, El, Icon, Key, PayloadHoverPhase, col, el, icon, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit, MenuItem, context_menu};

use inkling_app_state::{
    CaptureTab, CardDrag, InklingApp, Route, SettingsTab, SpaceDrag, SpaceMenu, UpdateNotice,
    UpdateStage,
};

/// Builds the full sidebar panel shown on the left of `SplitView`.
#[must_use]
pub fn sidebar_view(s: &InklingApp, k: &Kit) -> El {
    let mut mid = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .gap(20.0)
        .child(sidebar_primary_nav(s, k))
        .child(space_group(s, SpaceKind::Regular, k))
        .child(space_group(s, SpaceKind::Smart, k));

    if s.library.active_jobs > 0 {
        mid = mid.child(sidebar_jobs_card(s, k));
    }
    if let Some(ref err) = s.library.error_banner {
        mid = mid.child(sidebar_error_banner(err, k));
    }

    let mut sidebar = col()
        .key("inkling-sidebar")
        .w_full()
        .h_full()
        .gap(12.0)
        .child(sidebar_header(s, k))
        .child(mid);
    if let Some(ref update) = s.settings.update {
        sidebar = sidebar.child(sidebar_update(s, update, k));
    }
    sidebar.child(sidebar_footer(s, k))
}

/// The new version on offer, its download, and the restart that installs it.
fn sidebar_update(s: &InklingApp, update: &UpdateNotice, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let version = update.version.as_str();
    let missed = s.settings.update_missed.is_some();
    let (ic, label, detail) = match update.stage {
        UpdateStage::Available if missed => {
            (&icons::INFO, "Install failed", Some(version.to_owned()))
        }
        UpdateStage::Available => (
            &icons::DOWNLOAD,
            "Update available",
            Some(version.to_owned()),
        ),
        UpdateStage::Downloading { percent: 100 } => (&icons::CHECK, "Verifying download", None),
        UpdateStage::Downloading { percent } => {
            (&icons::DOWNLOAD, "Downloading", Some(format!("{percent}%")))
        }
        UpdateStage::Ready { failed: false } => {
            (&icons::CHECK, "Restart to update", Some(version.to_owned()))
        }
        UpdateStage::Ready { failed: true } => {
            (&icons::INFO, "Install failed", Some(version.to_owned()))
        }
        UpdateStage::Installing => (&icons::REFRESH, "Installing…", None),
        UpdateStage::Failed => (&icons::REFRESH, "Download failed", Some(version.to_owned())),
    };

    let mut main = row()
        .key("sidebar-update")
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(10.0)
        .min_h(32.0)
        .child(icon(ic, 15.0).color(t.accent_strong))
        .child(
            text(label)
                .font(inkling_rune_kit::sized(k.ty.ui_medium, 13.0))
                .color(t.ink_strong)
                .grow(1.0)
                .min_w(0.0),
        );
    if let Some(ref detail) = detail {
        main = main.child(
            text(detail.clone())
                .font(inkling_rune_kit::sized(k.ty.mono, 11.0))
                .color(t.muted),
        );
    }
    if update.offer().is_some() {
        let name = detail.map_or_else(|| label.to_owned(), |detail| format!("{label}, {detail}"));
        main = main
            .role("button")
            .label(name)
            .focusable(true)
            .on_press(InklingApp::take_update_offer);
    }

    let mut head = row().w_full().items_center().gap(8.0).child(main);
    let downloading = match update.stage {
        UpdateStage::Downloading { percent } => Some(percent),
        _ => None,
    };
    if downloading.is_some_and(|percent| percent < 100) {
        head = head.child(
            IconButton::new(&icons::CLOSE)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .label("Cancel download")
                .on_press(InklingApp::cancel_update)
                .build(k)
                .key("sidebar-update-cancel"),
        );
    }

    let mut card = col()
        .key("sidebar-update-card")
        .w_full()
        .px(10.0)
        .py(6.0)
        .radius(10.0)
        .fill(t.surface)
        .border(1.0, t.border)
        .gap(6.0)
        .child(head);
    if let Some(percent) = downloading {
        card = card.child(goo_progress_el(
            180.0,
            14.0,
            s.clock_secs,
            f64::from(percent) / 100.0,
            t.accent,
        ));
    }
    card
}

fn sidebar_header(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    row()
        .key("sidebar-header")
        .w_full()
        .items_center()
        .justify_between()
        .px(10.0)
        .pt(4.0)
        .pb(8.0)
        .child(
            row()
                .items_center()
                .gap(10.0)
                .child(s.blot.figure_el(&s.mascot, s.clock_secs, 26.0, &t))
                .child(
                    text("inkling")
                        .font(inkling_rune_kit::sized(k.ty.body_medium, 17.0))
                        .color(t.ink_strong),
                ),
        )
        .child(
            row()
                .key("sidebar-add-btn")
                .role("button")
                .label("Add to library")
                .focusable(true)
                .items_center()
                .gap(5.0)
                .px(9.0)
                .py(5.0)
                .radius(8.0)
                .on_press(|app: &mut InklingApp| app.open_capture(CaptureTab::Note))
                .child(icon(&icons::PLUS, 13.0).color(t.muted))
                .child(
                    text("Add")
                        .font(inkling_rune_kit::sized(k.ty.ui_medium, 12.5))
                        .color(t.ink_soft),
                ),
        )
}

fn sidebar_primary_nav(s: &InklingApp, k: &Kit) -> El {
    col()
        .w_full()
        .gap(2.0)
        .child(nav_row(
            "nav-everything",
            &icons::EVERYTHING,
            "Everything",
            Some(s.library.active_count()),
            matches!(s.route, Route::Everything),
            |app: &mut InklingApp| app.navigate(Route::Everything),
            k,
        ))
        .child(nav_row(
            "nav-shuffle",
            &icons::SHUFFLE,
            "Shuffle",
            None,
            matches!(s.route, Route::Shuffle),
            |app: &mut InklingApp| app.navigate(Route::Shuffle),
            k,
        ))
}

fn sidebar_jobs_card(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    col()
        .key("sidebar-goo-jobs")
        .w_full()
        .px(10.0)
        .py(8.0)
        .radius(10.0)
        .fill(t.surface)
        .border(1.0, t.border)
        .gap(6.0)
        .child(
            text(format!("Indexing {} item(s)…", s.library.active_jobs))
                .font(inkling_rune_kit::sized(k.ty.small, 11.5))
                .color(t.ink_soft),
        )
        .child(goo_progress_el(180.0, 14.0, s.clock_secs, 0.65, t.accent))
}

fn sidebar_error_banner(err: &str, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    row()
        .key("sidebar-error-banner")
        .w_full()
        .items_center()
        .justify_between()
        .gap(8.0)
        .px(10.0)
        .py(8.0)
        .radius(10.0)
        .fill(t.danger_soft)
        .border(1.0, t.danger)
        .child(
            text(err)
                .font(inkling_rune_kit::sized(k.ty.small, 11.5))
                .color(t.danger)
                .wrap()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            IconButton::new(&icons::CLOSE)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .label("Dismiss error")
                .on_press(|app: &mut InklingApp| {
                    app.library.error_banner = None;
                    app.sync_mascot_mood();
                })
                .build(k)
                .key("sidebar-error-dismiss"),
        )
}

fn sidebar_footer(s: &InklingApp, k: &Kit) -> El {
    col()
        .w_full()
        .gap(2.0)
        .pt(8.0)
        .child(el().px(10.0).w_full().child(inkling_rune_kit::hairline(k)))
        .child(el().h(6.0))
        .child(nav_row(
            "nav-trash",
            &icons::TRASH,
            "Trash",
            Some(s.library.trash_count()),
            matches!(s.route, Route::Trash),
            |app: &mut InklingApp| app.navigate(Route::Trash),
            k,
        ))
        .child(nav_row(
            "nav-settings",
            &icons::SETTINGS,
            "Settings",
            None,
            matches!(s.modal, Some(inkling_app_state::ModalKind::Settings(_))),
            |app: &mut InklingApp| app.open_settings(SettingsTab::General),
            k,
        ))
}

/// One sidebar heading and its rows: Piles are Regular Spaces, Trails are Smart Spaces.
fn space_group(s: &InklingApp, kind: SpaceKind, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let (title, new_label, empty, button_key, list_key) = match kind {
        SpaceKind::Smart => (
            "Trails",
            "Create new Trail",
            "No Trails yet",
            "sidebar-new-trail-btn",
            "sidebar-trails-list",
        ),
        SpaceKind::Regular => (
            "Piles",
            "Create new Pile",
            "No Piles yet",
            "sidebar-new-space-btn",
            "sidebar-spaces-list",
        ),
    };

    let header = row()
        .w_full()
        .items_center()
        .justify_between()
        .px(10.0)
        .pt(2.0)
        .child(
            text(title)
                .font(inkling_rune_kit::sized(k.ty.small_medium, 11.5))
                .color(t.muted),
        )
        .child(
            IconButton::new(&icons::PLUS)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .label(new_label)
                .on_press(move |app: &mut InklingApp| {
                    app.open_new_space();
                    app.new_space.kind = kind;
                })
                .build(k)
                .key(button_key),
        );

    let mut list = col().key(list_key).w_full().gap(2.0);
    let mut spaces = s
        .library
        .spaces
        .iter()
        .filter(|space| space.kind == kind)
        .peekable();
    if spaces.peek().is_none() {
        list = list.child(
            el().px(10.0).py(6.0).child(
                text(empty)
                    .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                    .color(t.faint),
            ),
        );
    }
    for space in spaces {
        let entry = space_group_row(s, space, kind == SpaceKind::Smart, k);
        list = list.child(arrangeable(entry, space));
    }

    col().w_full().gap(6.0).child(header).child(list)
}

/// Lets a row be dragged or moved to a new place, and lets cards be dropped on a Pile.
fn arrangeable(entry: El, space: &Space) -> El {
    let (id, kind) = (space.id.clone(), space.kind);
    let drag = SpaceDrag {
        id: id.clone(),
        kind,
    };
    let (menu_id, key_id, hover_id) = (id.clone(), id.clone(), id.clone());
    let (order_id, file_id) = (id.clone(), id);

    let entry = entry
        .drag_payload(drag)
        .drag_preview_label(space.name.clone())
        .accepts_payload(move |_: &InklingApp, payload: &DragPayload| {
            payload.downcast_ref::<SpaceDrag>().map_or_else(
                || kind == SpaceKind::Regular && payload.downcast_ref::<CardDrag>().is_some(),
                |drag| drag.kind == kind,
            )
        })
        .on_payload_hover(move |app: &mut InklingApp, hover, _| {
            if hover.phase() != PayloadHoverPhase::Leave {
                app.drop_row = Some(hover_id.clone());
            } else if app.drop_row.as_ref() == Some(&hover_id) {
                app.drop_row = None;
            }
        })
        .on_payload_drop_as(move |app: &mut InklingApp, drag: &SpaceDrag, _, _| {
            app.move_space(&drag.id, &order_id);
        })
        .on_secondary_press(move |app: &mut InklingApp, at, _| {
            app.space_menu = Some(SpaceMenu {
                id: menu_id.clone(),
                at,
            });
        })
        .on_key(move |app: &mut InklingApp, event, _| {
            let steps = match event.key {
                Key::Up if event.mods.alt => -1,
                Key::Down if event.mods.alt => 1,
                _ => return false,
            };
            app.step_space(&key_id, steps);
            true
        });

    if kind == SpaceKind::Regular {
        entry.on_payload_drop_as(move |app: &mut InklingApp, drag: &CardDrag, _, _| {
            app.add_to_pile(&file_id, &drag.0);
        })
    } else {
        entry
    }
}

/// The right-click menu on a Pile or Trail: move it up or down.
#[must_use]
pub fn space_menu_el(s: &InklingApp, k: &Kit, layer: &mut Vec<El>) -> Option<El> {
    let menu = s.space_menu.as_ref()?;
    let kind = match s.library.space_by_id(&menu.id)?.kind {
        SpaceKind::Regular => "Pile",
        SpaceKind::Smart => "Trail",
    };
    let shuffled = menu.id.clone();
    let mut built = context_menu("space-menu", el(), Some(menu.at))
        .label("Sidebar item actions")
        .min_width(180.0)
        .on_close(|app: &mut InklingApp| app.space_menu = None)
        .item(
            MenuItem::new(format!("Shuffle this {kind}"))
                .key("space-menu-shuffle")
                .on_select(move |app: &mut InklingApp| {
                    app.space_menu = None;
                    app.start_shuffle(Some(shuffled.clone()));
                }),
        );
    for (label, key, steps) in [
        ("Move up", "space-menu-up", -1),
        ("Move down", "space-menu-down", 1),
    ] {
        if s.space_neighbor(&menu.id, steps).is_none() {
            continue;
        }
        let id = menu.id.clone();
        built = built.item(
            MenuItem::new(label)
                .key(key)
                .on_select(move |app: &mut InklingApp| {
                    app.space_menu = None;
                    app.step_space(&id, steps);
                }),
        );
    }
    Some(built.build(k, layer))
}

fn space_group_row(s: &InklingApp, space: &inkling_protocol::Space, is_smart: bool, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let sid = space.id.clone();
    let active = matches!(&s.route, Route::Space(id) if id == &sid);
    let count = s.library.space_count(space);
    let press_id = sid.clone();
    let display_name = truncate_sidebar_label(&space.name, 20);
    let dropping = s.drop_row.as_deref() == Some(sid.as_str());

    row()
        .key(format!("nav-space-{sid}"))
        .role("button")
        .focusable(true)
        .w_full()
        .items_center()
        .justify_between()
        .gap(8.0)
        .min_h(30.0)
        .px(10.0)
        .py(6.0)
        .radius(8.0)
        .fill(if active || dropping {
            t.hover
        } else {
            rune::Color::TRANSPARENT
        })
        .on_press(move |app: &mut InklingApp| {
            app.navigate(Route::Space(press_id.clone()));
        })
        .child(
            row()
                .items_center()
                .gap(10.0)
                .grow(1.0)
                .min_w(0.0)
                .child(space_tile(space.color, is_smart, k))
                .child(
                    text(display_name)
                        .font(if active {
                            inkling_rune_kit::sized(k.ty.ui_medium, 13.0)
                        } else {
                            inkling_rune_kit::sized(k.ty.ui, 13.0)
                        })
                        .color(if active { t.ink_strong } else { t.ink_soft }),
                ),
        )
        .child(count_label(count, active, k))
}

fn truncate_sidebar_label(name: &str, max_chars: usize) -> String {
    if name.chars().count() > max_chars {
        let mut out: String = name.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    } else {
        name.to_owned()
    }
}

fn nav_row(
    key: &'static str,
    ic: &'static Icon,
    label: &'static str,
    count: Option<usize>,
    active: bool,
    on_press: fn(&mut InklingApp),
    k: &Kit,
) -> El {
    let t = k.ext::<InklingTokens>();
    let mut r = row()
        .key(key)
        .role("button")
        .focusable(true)
        .w_full()
        .items_center()
        .justify_between()
        .gap(8.0)
        .min_h(32.0)
        .px(10.0)
        .py(7.0)
        .radius(8.0)
        .fill(if active {
            t.hover
        } else {
            rune::Color::TRANSPARENT
        })
        .on_press(on_press)
        .child(
            row()
                .items_center()
                .gap(10.0)
                .child(icon(ic, 15.0).color(if active { t.accent_strong } else { t.muted }))
                .child(
                    text(label)
                        .font(if active {
                            inkling_rune_kit::sized(k.ty.ui_medium, 13.0)
                        } else {
                            inkling_rune_kit::sized(k.ty.ui, 13.0)
                        })
                        .color(if active { t.ink_strong } else { t.ink_soft }),
                ),
        );
    if let Some(n) = count {
        r = r.child(count_label(n, active, k));
    }
    r
}

/// Right-aligned tabular count shared by nav and Space rows.
fn count_label(n: usize, active: bool, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    text(n.to_string())
        .font(inkling_rune_kit::sized(k.ty.mono, 11.0))
        .color(if active { t.ink_soft } else { t.muted })
}
