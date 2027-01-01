//! Export and Restore as a person presses them in Settings, against real libraries.

use inkling_app::host::{DesktopArgs, boot_desktop_session, take_staged_init};
use inkling_app::state::{ModalKind, SettingsTab};
use inkling_qa::QaDriver;

/// Presses `button` in Settings → Library and answers the folder picker with `folder`.
fn choose(drv: &mut QaDriver, button: &str, folder: &std::path::Path) {
    drv.open_modal(ModalKind::Settings(SettingsTab::Library));
    drv.click_key(button).expect("button");
    drv.settle(2);
    drv.rt
        .resolve_file_dialog(Some(folder.to_path_buf()))
        .expect("a folder picker was open");
    drv.settle(2);
}

#[test]
fn a_backup_exported_from_settings_restores_into_another_library() {
    let root = tempfile::tempdir().expect("root");
    let backups = root.path().join("backups");
    let session = |name: &str| {
        let args = DesktopArgs {
            library: Some(root.path().join(name)),
            demo: false,
            port: 0,
            receiver_ports: vec![0],
            links: Vec::new(),
        };
        let session = boot_desktop_session(&args).expect("boot");
        (session, QaDriver::new(take_staged_init(), (1440.0, 900.0)))
    };

    let (first, mut drv) = session("first");
    drv.act(inkling_app::InklingApp::create_untitled_note_and_open);
    // The note is written in the background.
    std::thread::sleep(std::time::Duration::from_millis(300));
    choose(&mut drv, "settings-export-backup-btn", &backups);
    let toast = drv.rt.state.toast.clone().expect("export toast");
    assert!(!toast.is_error, "{toast:?}");
    assert_eq!(
        drv.rt.state.settings.last_backup_label.as_deref(),
        Some("Last backup in the last day · 1 item")
    );
    drv.click_key("settings-show-library-btn").expect("show");
    drv.settle(2);
    let shown = drv.rt.take_path_requests();
    assert_eq!(shown.len(), 1, "{shown:?}");
    first.shutdown();
    let exported = std::fs::read_dir(&backups)
        .expect("backups")
        .next()
        .expect("one backup")
        .expect("entry")
        .path();

    let (second, mut drv) = session("second");
    assert_eq!(drv.rt.state.library.cards.len(), 0);
    choose(&mut drv, "settings-restore-backup-btn", &exported);
    let toast = drv.rt.state.toast.clone().expect("restore toast");
    assert!(!toast.is_error, "{toast:?}");
    assert_eq!(drv.rt.state.library.cards.len(), 1);
    second.shutdown();
}
