//! Native OS menu bar and macOS Dock menu definitions for Inkling.
//!
//! Wires `Inkling` (About, Check for Updates, Settings), `File`, `Edit`, `View`, `Window`,
//! `Help`, and the macOS Dock menu directly to [`InklingApp`] state transitions.

use inkling_rune_kit::InklingThemeMode;
use rune::{MenuItem, Tx};

use inkling_app_state::{CaptureTab, InklingApp, ModalKind, Route, SettingsTab};

fn parse_eq(spec: &str) -> rune::Shortcut {
    spec.parse().expect("valid static menu shortcut")
}

/// Constructs the full native menu bar and macOS Dock menu for [`InklingApp`].
#[must_use]
pub fn build_native_menu_items() -> Vec<MenuItem<InklingApp>> {
    let mut items = Vec::with_capacity(36);
    items.extend(app_menu_items());
    items.extend(file_menu_items());
    items.extend(edit_menu_items());
    items.extend(view_menu_items());
    items.extend(help_and_dock_menu_items());
    items
}

fn app_menu_items() -> Vec<MenuItem<InklingApp>> {
    vec![
        // App menu (macOS "Inkling" menu; preserves native Hide / Quit items automatically)
        MenuItem::new("About Inkling", |s: &mut InklingApp, _: &mut Tx| {
            s.open_modal(ModalKind::About);
        })
        .id("app.about"),
        MenuItem::new("Check for Updates…", |s: &mut InklingApp, _: &mut Tx| {
            s.open_settings(SettingsTab::Updates);
        })
        .id("app.updates"),
        MenuItem::separator(),
        MenuItem::new("Settings…", |s: &mut InklingApp, _: &mut Tx| {
            s.open_settings(SettingsTab::General);
        })
        .id("app.settings")
        .key_equivalent(parse_eq("cmd+,")),
    ]
}

fn file_menu_items() -> Vec<MenuItem<InklingApp>> {
    vec![
        MenuItem::new("New Untitled Note", |s: &mut InklingApp, _: &mut Tx| {
            s.create_untitled_note_and_open();
        })
        .id("file.new-untitled")
        .menu("File")
        .key_equivalent(parse_eq("cmd+shift+n")),
        MenuItem::new("New Note…", |s: &mut InklingApp, _: &mut Tx| {
            s.open_capture(CaptureTab::Note);
        })
        .id("file.new-note")
        .menu("File")
        .key_equivalent(parse_eq("cmd+n")),
        MenuItem::new("Save Changes", |s: &mut InklingApp, _: &mut Tx| {
            s.save_active_detail();
        })
        .id("file.save")
        .menu("File")
        .key_equivalent(parse_eq("cmd+s")),
        MenuItem::new("New Quote", |s: &mut InklingApp, _: &mut Tx| {
            s.open_capture(CaptureTab::Quote);
        })
        .id("file.new-quote")
        .menu("File")
        .key_equivalent(parse_eq("cmd+shift+q")),
        MenuItem::new("Save Web Link…", |s: &mut InklingApp, _: &mut Tx| {
            s.open_capture(CaptureTab::Url);
        })
        .id("file.capture-url")
        .menu("File")
        .key_equivalent(parse_eq("cmd+l")),
        MenuItem::new("Take Screenshot…", |s: &mut InklingApp, _: &mut Tx| {
            s.take_screenshot();
        })
        .id("file.screenshot")
        .menu("File"),
        MenuItem::new("New Pile…", |s: &mut InklingApp, _: &mut Tx| {
            s.open_new_space();
        })
        .id("file.new-space")
        .menu("File"),
        MenuItem::separator().menu("File"),
        MenuItem::new("Import Bookmarks…", |s: &mut InklingApp, _: &mut Tx| {
            s.open_capture(CaptureTab::Import);
        })
        .id("file.import")
        .menu("File"),
        MenuItem::new(
            "Library Backup & Export…",
            |s: &mut InklingApp, _: &mut Tx| {
                s.open_settings(SettingsTab::Library);
            },
        )
        .id("file.export")
        .menu("File"),
    ]
}

fn edit_menu_items() -> Vec<MenuItem<InklingApp>> {
    vec![
        MenuItem::new("Find in Library…", |s: &mut InklingApp, _: &mut Tx| {
            s.focus_search();
        })
        .id("edit.find")
        .menu("Edit")
        .key_equivalent(parse_eq("cmd+k")),
        MenuItem::new("Command Palette…", |s: &mut InklingApp, _: &mut Tx| {
            s.open_command_mode();
        })
        .id("edit.command-palette")
        .menu("Edit")
        .key_equivalent(parse_eq("cmd+shift+p")),
        MenuItem::separator().menu("Edit"),
        MenuItem::new("Select All Cards", |s: &mut InklingApp, _: &mut Tx| {
            s.select_all_visible();
        })
        .id("edit.select-all")
        .menu("Edit"),
        MenuItem::new("Clear Selection", |s: &mut InklingApp, _: &mut Tx| {
            s.clear_selection();
        })
        .id("edit.clear-selection")
        .menu("Edit"),
        MenuItem::new(
            "Restore All from Trash",
            |s: &mut InklingApp, _: &mut Tx| {
                s.restore_all_trash();
            },
        )
        .id("edit.restore-all-trash")
        .menu("Edit"),
    ]
}

fn view_menu_items() -> Vec<MenuItem<InklingApp>> {
    vec![
        MenuItem::new("Everything", |s: &mut InklingApp, _: &mut Tx| {
            s.navigate(Route::Everything);
        })
        .id("view.everything")
        .menu("View")
        .key_equivalent(parse_eq("cmd+1")),
        MenuItem::new("Shuffle", |s: &mut InklingApp, _: &mut Tx| {
            s.navigate(Route::Shuffle);
        })
        .id("view.shuffle")
        .menu("View")
        .key_equivalent(parse_eq("cmd+2")),
        MenuItem::new("Trash", |s: &mut InklingApp, _: &mut Tx| {
            s.navigate(Route::Trash);
        })
        .id("view.trash")
        .menu("View")
        .key_equivalent(parse_eq("cmd+9")),
        MenuItem::separator().menu("View"),
        MenuItem::new("Toggle Sidebar", |s: &mut InklingApp, _: &mut Tx| {
            s.sidebar.toggle();
        })
        .id("view.sidebar")
        .menu("View")
        .key_equivalent(parse_eq("cmd+shift+b")),
        MenuItem::new("Toggle Inspector", |s: &mut InklingApp, _: &mut Tx| {
            s.inspector.toggle();
        })
        .id("view.inspector")
        .menu("View")
        .key_equivalent(parse_eq("cmd+alt+i")),
        MenuItem::separator().menu("View"),
        MenuItem::new("Larger Cards", |s: &mut InklingApp, _: &mut Tx| {
            s.step_card_size(1);
        })
        .id("view.zoom-in")
        .menu("View")
        .key_equivalent(parse_eq("cmd+=")),
        MenuItem::new("Smaller Cards", |s: &mut InklingApp, _: &mut Tx| {
            s.step_card_size(-1);
        })
        .id("view.zoom-out")
        .menu("View")
        .key_equivalent(parse_eq("cmd+-")),
        MenuItem::new("Reset Card Size", |s: &mut InklingApp, _: &mut Tx| {
            s.reset_card_size();
        })
        .id("view.zoom-reset")
        .menu("View")
        .key_equivalent(parse_eq("cmd+0")),
        MenuItem::separator().menu("View"),
        MenuItem::new("Dark Theme", |s: &mut InklingApp, _: &mut Tx| {
            s.set_theme(InklingThemeMode::Dark);
        })
        .id("view.theme-dark")
        .menu("View"),
        MenuItem::new("Light Theme", |s: &mut InklingApp, _: &mut Tx| {
            s.set_theme(InklingThemeMode::Light);
        })
        .id("view.theme-light")
        .menu("View"),
        MenuItem::new("Toggle High Contrast", |s: &mut InklingApp, _: &mut Tx| {
            let next = s
                .settings
                .theme
                .with_high_contrast(!s.settings.theme.is_high_contrast());
            s.set_theme(next);
        })
        .id("view.high-contrast")
        .menu("View"),
    ]
}

fn help_and_dock_menu_items() -> Vec<MenuItem<InklingApp>> {
    vec![
        MenuItem::new("Keyboard Shortcuts", |s: &mut InklingApp, _: &mut Tx| {
            s.open_modal(ModalKind::Shortcuts);
        })
        .id("help.shortcuts")
        .menu("Help")
        .key_equivalent(parse_eq("cmd+/")),
        MenuItem::new("Open Source Licenses", |s: &mut InklingApp, _: &mut Tx| {
            s.open_settings(SettingsTab::OpenSource);
        })
        .id("help.licenses")
        .menu("Help"),
        // macOS Dock menu quick actions
        MenuItem::new("New Note", |s: &mut InklingApp, _: &mut Tx| {
            s.open_capture(CaptureTab::Note);
        })
        .id("dock.new-note")
        .dock(),
        MenuItem::new("Save Web Link…", |s: &mut InklingApp, _: &mut Tx| {
            s.open_capture(CaptureTab::Url);
        })
        .id("dock.capture-url")
        .dock(),
        MenuItem::new("Open Shuffle", |s: &mut InklingApp, _: &mut Tx| {
            s.navigate(Route::Shuffle);
        })
        .id("dock.shuffle")
        .dock(),
    ]
}

/// Metadata summary of Inkling's native menu structure for QA and in-window Windows/Linux bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuDescriptor {
    pub menu: &'static str,
    pub id: &'static str,
    pub label: &'static str,
    pub shortcut: Option<&'static str>,
}

/// Canonical list of top-level menu descriptors verified by `inkling-qa`.
pub const MENU_DESCRIPTORS: &[MenuDescriptor] = &[
    MenuDescriptor {
        menu: "Inkling",
        id: "app.about",
        label: "About Inkling",
        shortcut: None,
    },
    MenuDescriptor {
        menu: "Inkling",
        id: "app.updates",
        label: "Check for Updates…",
        shortcut: None,
    },
    MenuDescriptor {
        menu: "Inkling",
        id: "app.settings",
        label: "Settings…",
        shortcut: Some("cmd+,"),
    },
    MenuDescriptor {
        menu: "File",
        id: "file.new-note",
        label: "New Note",
        shortcut: Some("cmd+n"),
    },
    MenuDescriptor {
        menu: "File",
        id: "file.screenshot",
        label: "Take Screenshot…",
        shortcut: None,
    },
    MenuDescriptor {
        menu: "File",
        id: "file.new-quote",
        label: "New Quote",
        shortcut: Some("cmd+shift+q"),
    },
    MenuDescriptor {
        menu: "File",
        id: "file.capture-url",
        label: "Save Web Link…",
        shortcut: Some("cmd+l"),
    },
    MenuDescriptor {
        menu: "File",
        id: "file.import",
        label: "Import Bookmarks…",
        shortcut: None,
    },
    MenuDescriptor {
        menu: "Edit",
        id: "edit.find",
        label: "Find in Library…",
        shortcut: Some("cmd+k"),
    },
    MenuDescriptor {
        menu: "Edit",
        id: "edit.command-palette",
        label: "Command Palette…",
        shortcut: Some("cmd+shift+p"),
    },
    MenuDescriptor {
        menu: "View",
        id: "view.everything",
        label: "Everything",
        shortcut: Some("cmd+1"),
    },
    MenuDescriptor {
        menu: "View",
        id: "view.shuffle",
        label: "Shuffle",
        shortcut: Some("cmd+2"),
    },
    MenuDescriptor {
        menu: "View",
        id: "view.trash",
        label: "Trash",
        shortcut: Some("cmd+9"),
    },
    MenuDescriptor {
        menu: "View",
        id: "view.sidebar",
        label: "Toggle Sidebar",
        shortcut: Some("cmd+shift+b"),
    },
    MenuDescriptor {
        menu: "View",
        id: "view.inspector",
        label: "Toggle Inspector",
        shortcut: Some("cmd+alt+i"),
    },
    MenuDescriptor {
        menu: "Help",
        id: "help.shortcuts",
        label: "Keyboard Shortcuts",
        shortcut: Some("cmd+/"),
    },
    MenuDescriptor {
        menu: "Help",
        id: "help.licenses",
        label: "Open Source Licenses",
        shortcut: None,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_full_native_menu_without_panicking() {
        let items = build_native_menu_items();
        assert!(items.len() >= 24);
    }
}
