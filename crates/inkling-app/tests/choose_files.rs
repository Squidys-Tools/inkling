//! The Add window's file picker saves what is chosen, as dropping the files does.

use inkling_app::state::InklingApp;
use inkling_app::{on_key, root_view};
use rune::{Env, Runtime};

#[test]
fn choosing_files_closes_the_add_window_and_hands_them_to_the_library() {
    let mut app = InklingApp::new_empty();
    app.open_capture(inkling_app::CaptureTab::Note);
    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.on_key = Some(on_key);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);

    let (x, y) = rt.find("capture-files-btn").expect("the button");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    assert!(rt.file_dialog_multiple(), "several files can be chosen");

    rt.resolve_file_dialog_files(Some(vec!["notes.pdf".into()]))
        .expect("a dialog is open");
    rt.frame(1.0 / 60.0);

    assert!(rt.state.modal.is_none(), "the Add window closes");
    // This app has no library behind it, which it says.
    assert!(rt.state.toast.is_some_and(|toast| toast.is_error));
}
