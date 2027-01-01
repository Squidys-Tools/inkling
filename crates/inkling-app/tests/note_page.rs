//! A written note opens as its page, where to-dos tick.

use inkling_app::state::InklingApp;
use inkling_app::{default_init, root_view};
use rune::{Env, Runtime};

fn window(app: InklingApp) -> Runtime<InklingApp> {
    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    rt
}

/// The middle of the first to-do box, from what the window tells a screen reader.
fn first_checkbox(rt: &Runtime<InklingApp>) -> (f32, f32) {
    let tree = rt.a11y_json();
    let role = tree.find(r#""o":"checkbox""#).expect("a to-do box");
    let start = tree[..role].rfind(r#""r":["#).expect("its place") + 5;
    let end = start + tree[start..].find(']').expect("the end of its place");
    let at: Vec<f32> = tree[start..end]
        .split(',')
        .map(|part| part.parse().expect("a number"))
        .collect();
    (at[0] + at[2] / 2.0, at[1] + at[3] / 2.0)
}

#[test]
fn a_written_note_opens_as_its_page_and_its_to_dos_tick() {
    let mut app = default_init();
    let id = app
        .library
        .cards
        .iter()
        .find(|card| card.kind.eq_ignore_ascii_case("note"))
        .expect("a note")
        .id
        .clone();
    app.library.bodies.insert(
        id.clone(),
        "Before the finish\n- [ ] sand the stiles\n- [x] buy tung oil".to_owned(),
    );
    app.open_item(id);
    let mut rt = window(app);

    assert!(rt.find("detail-note-page").is_some());
    assert!(rt.find("detail-body-editor").is_none());

    let (x, y) = first_checkbox(&rt);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0);
    rt.state.set_note_task(1, false);
    assert_eq!(
        rt.state.detail_body.text,
        "Before the finish\n- [x] sand the stiles\n- [ ] buy tung oil"
    );
    assert!(!rt.state.detail_dirty);
}

#[test]
fn a_new_note_opens_ready_to_write() {
    let mut app = default_init();
    app.create_untitled_note_and_open();
    let rt = window(app);

    assert!(rt.find("detail-body-editor").is_some());
    assert!(rt.find("detail-note-page").is_none());
}
