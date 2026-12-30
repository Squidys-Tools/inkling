//! Root desktop shell combining `rune_kit::shell::SplitView`, platform chrome,
//! workspace routes, modal scrims, and toast notices.

use std::time::Duration;

use inkling_rune_kit::{InklingTokens, icons, kit};
use rune::{Cx, El, PointerButton, Spring, col, el, row, text};
use rune_kit::shell::{self, PaneMotion, SidebarPeek, SidebarToggle, SplitView, Toolbar};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};

use inkling_app_state::{InklingApp, ModalKind, Route};
use inkling_views_library::{
    card_menu_el, inspector_view, item_detail_view, library_grid_view, quick_preview_modal_view,
    shuffle_view,
};

use crate::confirm_delete::confirm_delete_view;
use crate::confirm_import::{confirm_import_view, confirm_undo_import_view};
use crate::{
    about::about_modal_view,
    capture::{capture_modal_view, new_space_modal_view},
    onboarding::onboarding_view,
    settings::settings_modal_view,
    shortcuts::shortcuts_modal_view,
    sidebar::{sidebar_view, space_menu_el},
    topbar::workspace_topbar_view,
};

/// Top-level Rune view function for [`InklingApp`].
#[must_use]
pub fn root_view(s: &InklingApp, cx: &mut Cx<InklingApp>) -> El {
    let k = kit(s.settings.theme);
    let t = k.ext::<InklingTokens>();
    s.blot
        .set_still(s.settings.reduced_motion_override || cx.is_reduced_motion());
    let viewport = cx.window_size();
    let sidebar_w = if s.sidebar.is_open() {
        s.sidebar.width()
    } else {
        0.0
    };
    let inspector_w = if s.inspector.is_open() {
        s.inspector.width()
    } else {
        0.0
    };
    let main_width = (viewport.0 - sidebar_w - inspector_w - 24.0).max(320.0);

    let mut layer = Vec::new();
    let main_content = build_main_content(s, main_width, &k, &mut layer);
    let shell_el = build_split_shell(s, cx, main_content, &k);

    let mut root = el()
        .key("inkling-root")
        .w_full()
        .h_full()
        .fill(t.window)
        .on_drop_files(|app: &mut InklingApp, files, _| app.add_files(files))
        .on_paste_content(|app: &mut InklingApp, content, _| app.paste(content))
        // A mouse's side buttons step through the items opened, as Alt+Left and Right do.
        .on_button(|app: &mut InklingApp, button, _| {
            if !matches!(app.route, Route::Item(_)) || app.modal.is_some() {
                return false;
            }
            match button {
                PointerButton::Back => app.view_back(),
                PointerButton::Forward => app.view_forward(),
                _ => return false,
            }
            true
        })
        .child(shell_el)
        .children(layer);

    let mut layer = Vec::new();
    if let Some(menu) = card_menu_el(s, &k, &mut layer) {
        root = root.child(menu).children(layer);
    }
    let mut layer = Vec::new();
    if let Some(menu) = space_menu_el(s, &k, &mut layer) {
        root = root.child(menu).children(layer);
    }

    if let Some(ref toast) = s.toast {
        root = root.child(build_toast_overlay(toast, viewport, &k));
    }

    if let Some(ref modal) = s.modal {
        let dialog = modal_content(s, modal, &k);
        root = root.child(
            col()
                .key("modal-scrim")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .center()
                .fill(t.modal_scrim)
                .child(dialog),
        );
    }

    // Above any dialog, so a browser can be answered without losing what is open.
    if s.pairing_request.is_some() {
        root = root.child(pairing_prompt(&k).absolute((viewport.0 * 0.5 - 180.0).max(24.0), 56.0));
    }

    root
}

fn build_main_content(s: &InklingApp, main_width: f32, k: &Kit, layer: &mut Vec<El>) -> El {
    match &s.route {
        Route::Onboarding => onboarding_view(s, k),
        Route::Item(id) => item_detail_view(s, id, k),
        Route::Shuffle => shuffle_view(s, k, layer),
        Route::Everything | Route::Space(_) | Route::Trash => col()
            .w_full()
            .h_full()
            .min_h(0.0)
            .child(workspace_topbar_view(s, k))
            .child(library_grid_view(s, main_width, k, layer)),
    }
}

fn build_split_shell(s: &InklingApp, cx: &Cx<InklingApp>, main_content: El, k: &Kit) -> El {
    let mut toolbar = Toolbar::new().trailing(
        IconButton::new(&shell::INSPECTOR)
            .variant(IconButtonVariant::GhostMuted)
            .expanded(s.inspector.is_open())
            .label(if s.inspector.is_open() {
                "Hide inspector"
            } else {
                "Show inspector"
            })
            .on_press(|app: &mut InklingApp| app.inspector.toggle())
            .build(k)
            .key("inspector-toggle"),
    );
    if matches!(s.route, Route::Onboarding) {
        toolbar = toolbar.title("Welcome to Inkling");
    }

    SplitView::new(main_content)
        .sidebar(
            &s.sidebar,
            |app: &mut InklingApp| &mut app.sidebar,
            sidebar_view(s, k),
        )
        .inspector(
            &s.inspector,
            |app: &mut InklingApp| &mut app.inspector,
            inspector_view(s, k),
        )
        .toolbar(toolbar)
        .titlebar_inset(cx.titlebar_inset())
        .frame_inset(8.0)
        .toolbar_in_panel()
        .sidebar_padding(12.0, 10.0)
        .sidebar_toggle(
            SidebarToggle::new()
                .size(ControlSize::Regular)
                .past_lights(14.0)
                .edge(14.0)
                .gap(4.0)
                .in_header(),
        )
        .pane_motion(
            PaneMotion::new()
                .spring(Spring::new(0.28, 0.0))
                .scale_with_width(480.0, 0.14, 0.28)
                .fade_tail(0.14),
        )
        .sidebar_peek(
            SidebarPeek::new()
                .edge(14.0, Duration::from_millis(40))
                .toggle_delay(Duration::from_millis(80))
                .below(52.0)
                .hold(14.0, Duration::from_millis(90))
                .spring(Spring::new(0.18, 0.0)),
        )
        .reduced_motion(s.settings.reduced_motion_override || cx.is_reduced_motion())
        .build(k)
}

fn build_toast_overlay(
    toast: &inkling_app_state::ToastNotice,
    viewport: (f32, f32),
    k: &Kit,
) -> El {
    let t = k.ext::<InklingTokens>();
    let mut toast_row = row()
        .key("inkling-toast")
        .absolute(
            (viewport.0 * 0.5 - 180.0).max(24.0),
            (viewport.1 - 56.0).max(24.0),
        )
        .w(360.0)
        .items_center()
        .justify_between()
        .gap(8.0)
        .px(14.0)
        .py(6.0)
        .radius(10.0)
        .fill(t.raised)
        .border(
            1.0,
            if toast.is_error {
                t.danger
            } else {
                t.border_strong
            },
        )
        .child(
            text(toast.message.clone())
                .font(inkling_rune_kit::sized(k.ty.small_medium, 12.5))
                .color(if toast.is_error {
                    t.danger
                } else {
                    t.ink_strong
                })
                .wrap()
                .grow(1.0)
                .min_w(0.0),
        );
    let undo: Option<fn(&mut InklingApp)> = if toast.undo_space_delete {
        Some(InklingApp::undo_delete_space)
    } else if toast.undo_import {
        Some(InklingApp::ask_to_undo_import)
    } else if !toast.restorable.is_empty() {
        Some(InklingApp::undo_trash)
    } else if toast.refile.is_some() {
        Some(InklingApp::undo_filing)
    } else {
        None
    };
    if let Some(ref action_label) = toast.action_label
        && let Some(undo) = undo
    {
        toast_row = toast_row.child(
            Button::new(action_label.clone())
                .variant(ButtonVariant::Submit)
                .control_size(ControlSize::Regular)
                .on_press(undo)
                .build(k)
                .key("toast-action-btn"),
        );
    }
    toast_row.child(
        IconButton::new(&icons::CLOSE)
            .variant(IconButtonVariant::GhostMuted)
            .control_size(ControlSize::Regular)
            .label("Dismiss notice")
            .on_press(|app: &mut InklingApp| app.toast = None)
            .build(k)
            .key("toast-dismiss-btn"),
    )
}

fn pairing_prompt(k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    col()
        .key("pairing-prompt")
        .w(360.0)
        .padding(16.0)
        .gap(8.0)
        .radius(12.0)
        .fill(t.raised)
        .border(1.0, t.border_strong)
        .child(
            text("Connect this browser?")
                .font(inkling_rune_kit::sized(k.ty.small_medium, 14.0))
                .color(t.ink_strong),
        )
        .child(
            text("A browser extension wants to save to your library. Allow it only if you just pressed Connect.")
                .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                .color(t.muted)
                .w_full()
                .wrap(),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .justify_end()
                .child(
                    Button::new("Don't allow")
                        .variant(ButtonVariant::Ghost)
                        .on_press(|app: &mut InklingApp| app.answer_pairing(false))
                        .build(k)
                        .key("pairing-deny-btn"),
                )
                .child(
                    Button::new("Connect")
                        .variant(ButtonVariant::Submit)
                        .on_press(|app: &mut InklingApp| app.answer_pairing(true))
                        .build(k)
                        .key("pairing-allow-btn"),
                ),
        )
}

fn modal_content(s: &InklingApp, modal: &ModalKind, k: &Kit) -> El {
    match modal {
        ModalKind::Settings(tab) => settings_modal_view(s, *tab, k),
        ModalKind::Capture(tab) => capture_modal_view(s, *tab, k),
        ModalKind::NewSpace => new_space_modal_view(s, k),
        ModalKind::About => about_modal_view(s, k),
        ModalKind::Shortcuts => shortcuts_modal_view(s, k),
        ModalKind::ConfirmDelete(target) => confirm_delete_view(s, target, k),
        ModalKind::ConfirmImport => confirm_import_view(s, k),
        ModalKind::ConfirmUndoImport(last) => confirm_undo_import_view(last, k),
        ModalKind::QuickPreview(id) => quick_preview_modal_view(s, id, k),
    }
}
