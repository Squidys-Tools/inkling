//! A saved PDF's pages can be read in the app.

use std::time::Duration;

use inkling_app::root_view;
use inkling_app::state::InklingApp;
use inkling_app_state::demo_library_store;
use rune::{Env, Runtime};

/// A tall page and a wide one, both blank.
const TWO_PAGES: &[u8] = b"%PDF-1.4
1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj
2 0 obj<</Type/Pages/Kids[3 0 R 4 0 R]/Count 2>>endobj
3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 300]>>endobj
4 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 200]>>endobj
trailer<</Root 1 0 R>>
%%EOF";

#[test]
fn a_saved_pdf_opens_on_its_pages() {
    let library = std::env::temp_dir().join(format!("inkling-pdf-pages-{}", std::process::id()));
    std::fs::create_dir_all(&library).expect("tempdir");
    std::fs::write(library.join("paper.pdf"), TWO_PAGES).expect("file");

    let mut app = InklingApp::new_empty();
    app.library = demo_library_store();
    app.pictures.set_library(library.clone());
    let card = app
        .library
        .cards
        .iter_mut()
        .find(|card| card.kind.eq_ignore_ascii_case("pdf"))
        .expect("the PDF");
    card.local_asset_path = Some("paper.pdf".to_owned());
    let id = card.id.clone();
    app.open_item(id);

    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    let mut at = 0.0;
    // The file is read and drawn on another thread.
    for _ in 0..500 {
        rt.update(|app, _| {
            app.pdf.poll();
        });
        rt.invalidate();
        at += 1.0 / 60.0;
        rt.frame(at);
        if rt.state.pdf.page("paper.pdf", 0).is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(rt.state.pdf.sizes("paper.pdf").len(), 2);
    assert!(rt.state.pdf.page("paper.pdf", 0).is_some());
    assert!(rt.find("pdf-page-0-paper.pdf").is_some());

    // A thumbnail of each page sits beside them.
    for _ in 0..500 {
        rt.update(|app, _| {
            app.pdf.poll();
        });
        rt.invalidate();
        at += 1.0 / 60.0;
        rt.frame(at);
        if rt.state.pdf.thumbnail("paper.pdf", 1).is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(rt.state.pdf.thumbnail("paper.pdf", 1).is_some());

    // Zooming in makes the page wider, and Fit puts it back.
    let width = |rt: &Runtime<InklingApp>| rt.presented("pdf-page-0-paper.pdf").expect("page").0[2];
    let fitted = width(&rt);
    let press = |rt: &mut Runtime<InklingApp>, at: &mut f64, key: &str| {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key}"));
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        // Long enough for the layout to be measured and any scroll to land.
        for _ in 0..90 {
            *at += 1.0 / 60.0;
            rt.frame(*at);
        }
    };
    press(&mut rt, &mut at, "pdf-zoom-1");
    assert_eq!(rt.state.pdf.zoom(), 125);
    assert!((width(&rt) - (fitted * 1.25).round()).abs() < 1.0);
    press(&mut rt, &mut at, "pdf-zoom-0");
    assert!((width(&rt) - fitted).abs() < 1.0);

    // Pressing a thumbnail goes to its page.
    let top = |rt: &Runtime<InklingApp>| rt.presented("pdf-page-1-paper.pdf").expect("page").0[1];
    let below = top(&rt);
    press(&mut rt, &mut at, "pdf-thumb-1");
    assert!(top(&rt) < below - 100.0, "{} {below}", top(&rt));

    // The text is one press away, and leaving the pages lets go of the file.
    let (x, y) = rt.find("detail-reader-toggle").expect("the Edit button");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    at += 1.0 / 60.0;
    rt.frame(at);
    at += 1.0 / 60.0;
    rt.frame(at);
    assert!(rt.find("detail-body-editor").is_some());
    assert_eq!(rt.state.pdf.sizes("paper.pdf"), [] as [[f32; 2]; 0]);
    let _ = std::fs::remove_dir_all(&library);
}
