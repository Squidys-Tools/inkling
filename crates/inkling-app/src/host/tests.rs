use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use inkling_ai::Embedder;
use inkling_app_state::backend::{PersistenceSink, SqlitePersistenceSink};
use inkling_app_state::state::BackendFeed;
use inkling_app_state::{
    InklingApp, LibraryAnswer, Route, UpdateChannel, UpdateNotice, UpdateOffer, UpdateStage,
};
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_protocol::ItemKind;
use inkling_protocol::rpc::CreateSpaceInput;
use inkling_screenshots::capture::{Choice, Display, Frame, GrabError, ScreenHost};
use inkling_server::extension::ExtensionAccess;
use inkling_server::state::AppState;
use inkling_updater::{
    UpdateChannel as UpdaterChannel, UpdateController, UpdatePhase, UpdateState,
};
use sea_orm::ConnectionTrait as _;

use super::sink::LiveDesktopSink;
use super::updates::show_update;
use super::{DesktopArgs, LiveDesktopSession, boot_desktop_session, take_staged_init};

/// Boots a session and takes the window state it staged, one test at a time: the
/// staging slot belongs to the process, so tests booting side by side took each
/// other's window.
fn boot(args: &DesktopArgs) -> (LiveDesktopSession, InklingApp) {
    static BOOTING: Mutex<()> = Mutex::new(());
    let _one = BOOTING.lock().unwrap_or_else(PoisonError::into_inner);
    let session = boot_desktop_session(args).expect("boot embedded session");
    (session, take_staged_init())
}

#[test]
fn boots_real_embedded_desktop_session_and_exports_backup() {
    let dir = tempfile::tempdir().expect("tempdir");

    let args = DesktopArgs {
        library: Some(dir.path().to_path_buf()),
        demo: false,
        port: 0,
        receiver_ports: vec![0],
        links: Vec::new(),
    };
    let (session, mut app) = boot(&args);

    assert!(app.settings.receiver_port > 0);
    assert!(!app.settings.extension_connected);
    assert!(app.settings.mcp_endpoint.ends_with("/mcp"));
    assert_eq!(app.library.cards.len(), 0);

    app.create_untitled_note_and_open();
    app.export_library_backup(&dir.path().join("backups"));
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|t| !t.is_error && t.message.contains("Exported")),
        "expected successful backup toast, got {:?}",
        app.toast
    );

    session.shutdown();
}

/// Applies what the backend sends until `done` holds, as the window does on each wake.
fn wait_for(app: &mut InklingApp, done: impl Fn(&InklingApp) -> bool) {
    for _ in 0..250 {
        app.apply_backend_events();
        if done(app) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("the window never heard about it: {app:?}");
}

#[test]
fn a_browser_connects_and_its_saves_show_in_the_open_window() {
    let dir = tempfile::tempdir().expect("tempdir");
    let args = DesktopArgs {
        library: Some(dir.path().to_path_buf()),
        demo: false,
        port: 0,
        receiver_ports: vec![0],
        links: Vec::new(),
    };
    let (session, mut app) = boot(&args);
    let state = &session.host.as_ref().expect("live").state;

    let request = state.extension.request().expect("random").expect("request");
    wait_for(&mut app, |app| app.pairing_request.is_some());
    app.answer_pairing(true);
    assert!(app.pairing_request.is_none());
    wait_for(&mut app, |app| app.settings.extension_connected);
    assert!(matches!(
        state.extension.poll(&request),
        inkling_server::extension::PairingAnswer::Approved(_)
    ));

    let saved = session
        .runtime
        .block_on(
            state
                .db
                .create_note(inkling_protocol::rpc::CreateNoteInput {
                    title: Some("From the browser".to_owned()),
                    body: "A line worth keeping".to_owned(),
                    metadata: None,
                    sample: None,
                }),
        )
        .expect("save");
    state.emit_item_changed(&saved.detail.id);
    wait_for(&mut app, |app| {
        app.library.card_by_id(&saved.detail.id).is_some()
    });
    assert_eq!(app.library.bodies[&saved.detail.id], "A line worth keeping");

    app.disconnect_browsers();
    assert!(!app.settings.extension_connected);

    session.shutdown();
}

#[test]
fn a_link_saves_what_it_carries_and_then_points_at_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    // What an earlier version left waiting on disk is picked up at start.
    std::fs::create_dir_all(dir.path().join("inbox")).expect("inbox");
    std::fs::write(
        dir.path().join("inbox").join("left.json"),
        r#"{"version":1,"receivedAt":"2026-12-01T00:00:00Z","source":"companion","payload":{"kind":"note","version":1,"text":"Left in the inbox"}}"#,
    )
    .expect("write");
    let args = DesktopArgs {
        library: Some(dir.path().to_path_buf()),
        demo: false,
        port: 0,
        receiver_ports: vec![0],
        links: Vec::new(),
    };
    let (session, mut app) = boot(&args);
    assert_eq!(app.library.cards.len(), 1);

    app.open_link("inkling://quote?body=Stay%20curious&author=Someone");
    wait_for(&mut app, |app| app.library.cards.len() == 2);
    assert_eq!(app.route, Route::Everything);

    // A page the library already holds is opened instead of saved twice.
    app.open_link("inkling://save?url=https%3A%2F%2Fexample.invalid%2Fpage");
    wait_for(&mut app, |app| app.library.cards.len() == 3);
    app.open_link("inkling://save?url=https%3A%2F%2Fexample.invalid%2Fpage");
    wait_for(&mut app, |app| matches!(app.route, Route::Item(_)));
    assert_eq!(app.library.cards.len(), 3);

    app.open_link("inkling://search?q=curious");
    wait_for(&mut app, |app| app.search.text == "curious");
    assert_eq!(app.route, Route::Everything);

    app.open_link("inkling://nonsense");
    wait_for(&mut app, |app| {
        app.toast.as_ref().is_some_and(|toast| toast.is_error)
    });

    session.shutdown();
}

#[test]
fn auto_import_saves_what_arrives_in_the_watched_folder() {
    let dir = tempfile::tempdir().expect("tempdir");
    let shots = tempfile::tempdir().expect("shots");
    let args = DesktopArgs {
        library: Some(dir.path().to_path_buf()),
        demo: false,
        port: 0,
        receiver_ports: vec![0],
        links: Vec::new(),
    };
    let (session, mut app) = boot(&args);
    let state = &session.host.as_ref().expect("live").state;
    state.screenshots.lock().expect("lock").directories = vec![shots.path().to_path_buf()];

    app.settings.auto_capture_screenshots = true;
    app.sync_screenshot_import();
    std::thread::sleep(std::time::Duration::from_millis(300));
    image::RgbaImage::from_pixel(2, 2, image::Rgba([9, 9, 9, 255]))
        .save(shots.path().join("Screenshot 1.png"))
        .expect("write");
    wait_for(&mut app, |app| !app.library.cards.is_empty());
    assert_eq!(
        app.library.cards[0].source_label.as_deref(),
        Some("Screenshots")
    );

    session.shutdown();
}

/// A display of four white pixels, with no window system behind it.
struct BlankScreen;

impl ScreenHost for BlankScreen {
    fn grab(&self) -> Result<Vec<Frame>, GrabError> {
        Ok(vec![Frame {
            display: Display {
                x: 0,
                y: 0,
                width: 2,
                height: 2,
                primary: true,
            },
            image: image::RgbaImage::from_pixel(2, 2, image::Rgba([255; 4])),
        }])
    }
    fn open_overlays(&self, _: &[Display]) -> Result<(), GrabError> {
        Ok(())
    }
    fn show_overlays(&self) {}
    fn finish(&self) {}
}

#[test]
fn a_screenshot_lands_in_the_space_that_was_open() {
    let dir = tempfile::tempdir().expect("tempdir");
    let args = DesktopArgs {
        library: Some(dir.path().to_path_buf()),
        demo: false,
        port: 0,
        receiver_ports: vec![0],
        links: Vec::new(),
    };
    let (session, mut app) = boot(&args);

    // Without a window system, the person is told why nothing happened.
    app.take_screenshot();
    wait_for(&mut app, |app| {
        app.toast.as_ref().is_some_and(|toast| toast.is_error)
    });

    let state = &session.host.as_ref().expect("live").state;
    state.screen.set_host(Arc::new(BlankScreen));
    let space = session
        .runtime
        .block_on(state.db.create_space(CreateSpaceInput {
            name: "Shots".to_owned(),
            color: None,
        }))
        .expect("space");
    app.toast = None;
    app.route = Route::Space(space.id.clone());
    app.take_screenshot();
    for _ in 0..250 {
        if state.screen.choose(Choice::Screen { overlay: None }) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    wait_for(&mut app, |app| {
        app.library.cards.iter().any(|card| {
            app.library
                .space_members
                .get(&space.id)
                .is_some_and(|members| members.contains(&card.id))
        })
    });
    assert_eq!(app.library.cards[0].kind, "Image");
    assert!(app.toast.is_none());

    session.shutdown();
}

/// Stands in for the real model: everything about baking means the same thing.
struct Meanings;

impl Embedder for Meanings {
    fn model_id(&self) -> &'static str {
        "meanings"
    }

    fn dimensions(&self) -> usize {
        2
    }

    fn embed(&self, text: &str) -> Result<Vec<f32>, inkling_ai::AiError> {
        let baking = ["sourdough", "loaf", "baking", "bread"]
            .iter()
            .any(|word| text.to_lowercase().contains(word));
        Ok(if baking {
            vec![1.0, 0.0]
        } else {
            vec![0.0, 1.0]
        })
    }

    fn similarity_floor(&self) -> f32 {
        0.5
    }
}

/// A note whose stored meaning is `vector`; returns its id.
async fn note_meaning(db: &LibraryDb, title: &str, body: &str, vector: &[f32]) -> String {
    let note = db
        .create_note(inkling_protocol::rpc::CreateNoteInput {
            title: Some(title.to_owned()),
            body: body.to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("note");
    db.upsert_embedding(
        &note.detail.id,
        inkling_protocol::rpc::SimilarityBy::Text,
        Meanings.model_id(),
        vector,
    )
    .await
    .expect("vector");
    note.detail.id
}

/// Writes a library as an earlier version left it: a note, and a Trail that finds it.
async fn library_with_a_trail(folder: &std::path::Path, trail: &str, word: &str) -> LibraryDb {
    let (db, _) = SqlitePersistenceSink::load_library_store(folder)
        .await
        .expect("library");
    db.create_note(inkling_protocol::rpc::CreateNoteInput {
        title: Some(format!("All about {word}")),
        body: String::new(),
        metadata: None,
        sample: None,
    })
    .await
    .expect("note");
    db.conn()
        .execute_unprepared(&format!(
            "INSERT INTO spaces (id, name, color, query, kind, position, created_at, updated_at)
             VALUES ('{trail}', '{trail}', 'green', '{{\"text\":\"{word}\"}}', 'smart', 0, 1, 1)"
        ))
        .await
        .expect("trail");
    db
}

#[test]
fn trails_open_as_piles_from_the_library_and_from_a_backup() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (library, elsewhere) = (dir.path().join("library"), dir.path().join("elsewhere"));
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let backup = runtime.block_on(async {
        library_with_a_trail(&library, "ferries", "ferry").await;
        let other = library_with_a_trail(&elsewhere, "kilns", "kiln").await;
        inkling_sync::export_library(
            &other,
            &LibraryPaths::new(&elsewhere),
            &dir.path().join("backups"),
            0,
        )
        .await
        .expect("export")
    });

    let args = DesktopArgs {
        library: Some(library),
        demo: false,
        port: 0,
        receiver_ports: vec![0],
        links: Vec::new(),
    };
    let (session, mut app) = boot(&args);
    assert_eq!(app.library.space_members["ferries"].len(), 1);

    app.restore_library_backup(std::path::Path::new(&backup.directory));
    assert!(
        app.toast.as_ref().is_some_and(|toast| !toast.is_error),
        "{:?}",
        app.toast
    );
    assert_eq!(app.library.cards.len(), 2);
    for (pile, word) in [("ferries", "ferry"), ("kilns", "kiln")] {
        let held = &app.library.space_members[pile];
        assert_eq!(held.len(), 1, "{pile}");
        let card = held.iter().next().and_then(|id| app.library.card_by_id(id));
        let title = card.and_then(|card| card.title.clone());
        assert_eq!(title, Some(format!("All about {word}")));
    }

    session.shutdown();
}

#[test]
fn a_search_finds_a_note_by_meaning() {
    let dir = tempfile::tempdir().expect("tempdir");
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let embedder: Arc<dyn Embedder> = Arc::new(Meanings);
    let (db, starter) = runtime.block_on(async {
        let (db, _) = SqlitePersistenceSink::load_library_store(dir.path())
            .await
            .expect("library");
        let note = db
            .create_note(inkling_protocol::rpc::CreateNoteInput {
                title: Some("Starter".to_owned()),
                body: "Feed it daily, then make a crusty loaf.".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("note");
        let vector = embedder.embed("loaf").expect("embed");
        db.upsert_embedding(
            &note.detail.id,
            inkling_protocol::rpc::SimilarityBy::Text,
            embedder.model_id(),
            &vector,
        )
        .await
        .expect("vector");
        // Shares no word with the first note, only its meaning.
        let loaf = note_meaning(&db, "Crumb", "Open and glossy.", &vector).await;
        (db, (note.detail.id, loaf))
    });
    let db_for_state = db.clone();
    let sink = LiveDesktopSink::new(
        SqlitePersistenceSink::new(db.clone(), runtime.handle()),
        db,
        LibraryPaths::new(dir.path()),
        Arc::new(UpdateController::new("0.0.0", dir.path().join("updates"))),
        Arc::new(ExtensionAccess::open(dir.path())),
        runtime.handle().clone(),
        AppState::new(db_for_state, LibraryPaths::new(dir.path())),
        BackendFeed::channel().0,
        Arc::default(),
        Arc::clone(&embedder),
    );

    sink.request_search("sourdough");
    sink.request_search("baking bread");
    sink.request_similar(&starter.0);
    let mut answers = Vec::new();
    for _ in 0..100 {
        answers.extend(sink.take_answers());
        if answers.len() == 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    // Only the latest search is answered, and no word of it is in the note.
    assert_eq!(answers.len(), 2, "{answers:?}");
    for answer in answers {
        match answer {
            LibraryAnswer::Query { query, ids } => {
                assert_eq!(query, "baking bread");
                assert_eq!(ids.len(), 2);
            }
            LibraryAnswer::Similar { id, ids } => {
                assert_eq!(id, starter.0);
                assert_eq!(ids, std::slice::from_ref(&starter.1));
            }
            other => panic!("unexpected {other:?}"),
        }
    }
}

#[test]
fn a_dropped_file_becomes_a_card_of_its_kind() {
    let dir = tempfile::tempdir().expect("tempdir");
    let picture = dir.path().join("sketch.png");
    std::fs::write(&picture, b"\x89PNG\r\n\x1a\n").expect("file");
    let args = DesktopArgs {
        library: Some(dir.path().join("library")),
        demo: false,
        port: 0,
        receiver_ports: vec![0],
        links: Vec::new(),
    };
    let (session, mut app) = boot(&args);

    app.open_new_space();
    app.new_space.name = rune::TextEdit::new("Sketches");
    app.submit_new_space();
    let pile = app.library.spaces[0].id.clone();

    app.add_files(&[picture, dir.path().join("missing.pdf")]);
    for _ in 0..100 {
        app.sync_library();
        if app.toast.as_ref().is_some_and(|toast| toast.is_error) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    assert_eq!(app.library.cards.len(), 1);
    assert_eq!(
        ItemKind::parse_or_default(&app.library.cards[0].kind),
        ItemKind::Image
    );
    assert_eq!(app.library.cards[0].title.as_deref(), Some("sketch.png"));
    assert!(app.library.space_members[&pile].contains(&app.library.cards[0].id));
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|toast| toast.is_error && toast.message.contains("missing.pdf"))
    );

    // Pasting over an open Pile saves into it, and leaves a half-typed note alone.
    app.route = Route::Space(pile.clone());
    app.capture.note_body = rune::TextEdit::new("half typed");
    let pasted = rune::ClipboardImage::from_rgba(1, 1, &[255, 0, 0, 255]).expect("png");
    app.paste(&rune::ClipboardContent::default().with_image(pasted));
    app.paste(&"example.com/story".into());
    app.paste(&"Buy oat milk\nand bread".into());
    assert_eq!(app.capture.note_body.text, "half typed");
    for _ in 0..100 {
        app.sync_library();
        if app.library.space_members[&pile].len() == 4 {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let kinds: Vec<_> = app
        .library
        .cards
        .iter()
        .map(|card| ItemKind::parse_or_default(&card.kind))
        .collect();
    assert_eq!(app.library.space_members[&pile].len(), 4, "{kinds:?}");
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| **kind == ItemKind::Image)
            .count(),
        2
    );
    assert!(kinds.contains(&ItemKind::Article) && kinds.contains(&ItemKind::Note));
    assert!(
        app.library
            .cards
            .iter()
            .any(|card| card.source_url.as_deref() == Some("https://example.com/story"))
    );

    // Adding what is already here opens it and saves nothing.
    app.route = Route::Everything;
    app.toast = None;
    let held = app.library.cards.len();
    app.add_files(&[dir.path().join("sketch.png")]);
    for _ in 0..100 {
        app.sync_library();
        if app.toast.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(app.library.cards.len(), held);
    assert!(matches!(app.route, Route::Item(_)), "{:?}", app.route);

    session.shutdown();
}

#[test]
fn offers_download_then_install_and_a_retry_after_a_failure() {
    let release = inkling_updater::ReleaseInfo {
        version: "9.0.0".to_owned(),
        tag_name: "v9.0.0".to_owned(),
        notes: String::new(),
        published_at: None,
        asset_name: "Inkling.AppImage".to_owned(),
        asset_url: "https://example.com/Inkling.AppImage".to_owned(),
        asset_size: 1,
        expected_sha256: None,
    };
    let mut app = InklingApp::new_empty();
    let mut state = UpdateState {
        current_version: "1.0.0".to_owned(),
        channel: UpdaterChannel::Nightly,
        automatic_updates: true,
        can_install: true,
        missed_install: None,
        phase: UpdatePhase::Error {
            message: "no space left".to_owned(),
            release: Some(release.clone()),
        },
    };

    assert!(show_update(&mut app, &state));
    assert!(!show_update(&mut app, &state));
    assert_eq!(app.settings.update_channel, UpdateChannel::Beta);
    assert!(app.settings.automatic_updates);
    let offer = |app: &InklingApp| app.settings.update.as_ref().and_then(UpdateNotice::offer);
    assert_eq!(
        offer(&app),
        Some(UpdateOffer::Download {
            version: "9.0.0".to_owned()
        })
    );

    state.phase = UpdatePhase::Downloading {
        release: release.clone(),
        downloaded_bytes: 1,
        total_bytes: 4,
    };
    show_update(&mut app, &state);
    assert_eq!(
        app.settings.update.as_ref().map(|update| update.stage),
        Some(UpdateStage::Downloading { percent: 25 })
    );
    assert_eq!(offer(&app), None);

    // A copy that cannot replace itself is told where to go, not offered a button.
    state.can_install = false;
    state.phase = UpdatePhase::Available {
        release: release.clone(),
    };
    show_update(&mut app, &state);
    assert_eq!(app.settings.update, None);
    assert!(app.settings.update_status.contains("getinkling.dev"));
    state.can_install = true;

    state.missed_install = Some("9.0.0".to_owned());
    state.phase = UpdatePhase::Ready {
        release,
        staged_path: PathBuf::from("staged"),
        install_error: None,
    };
    show_update(&mut app, &state);
    assert_eq!(app.settings.update_missed.as_deref(), Some("9.0.0"));
    assert_eq!(
        offer(&app),
        Some(UpdateOffer::Install {
            version: "9.0.0".to_owned()
        })
    );
}

#[test]
fn an_opened_article_is_answered_with_its_shape() {
    let dir = tempfile::tempdir().expect("tempdir");
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let (db, id) = runtime.block_on(async {
        let (db, _) = SqlitePersistenceSink::load_library_store(dir.path())
            .await
            .expect("library");
        let saved = db
            .capture_url(inkling_protocol::rpc::CaptureUrlInput {
                source_url: "https://example.com/tides".to_owned(),
                capture_source: None,
                title: None,
            })
            .await
            .expect("capture");
        let mut metadata = serde_json::Map::new();
        metadata.insert(
            "articleHtml".to_owned(),
            "<h2>Tides</h2><p>Springs run higher.</p>".into(),
        );
        db.update_item(inkling_protocol::rpc::UpdateItemInput {
            id: saved.detail.id.clone(),
            title: None,
            description: None,
            body: Some("TidesSprings run higher.".to_owned()),
            body_format: None,
            note: None,
            source_url: None,
            source_label: None,
            local_asset_path: None,
            thumbnail_path: None,
            metadata: None,
            metadata_patch: Some(metadata),
        })
        .await
        .expect("read");
        (db, saved.detail.id)
    });
    let sink = LiveDesktopSink::new(
        SqlitePersistenceSink::new(db.clone(), runtime.handle()),
        db.clone(),
        LibraryPaths::new(dir.path()),
        Arc::new(UpdateController::new("0.0.0", dir.path().join("updates"))),
        Arc::new(ExtensionAccess::open(dir.path())),
        runtime.handle().clone(),
        AppState::new(db, LibraryPaths::new(dir.path())),
        BackendFeed::channel().0,
        Arc::default(),
        Arc::new(Meanings),
    );

    sink.request_article(&id);
    let mut answers = Vec::new();
    for _ in 0..100 {
        answers.extend(sink.take_answers());
        if !answers.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    let [LibraryAnswer::Article { markdown, .. }] = answers.as_slice() else {
        panic!("{answers:?}");
    };
    assert_eq!(markdown.as_deref(), Some("## Tides\n\nSprings run higher."));
}

#[test]
fn what_was_typed_in_an_open_item_survives_quitting() {
    let dir = tempfile::tempdir().expect("tempdir");
    let args = DesktopArgs {
        library: Some(dir.path().to_path_buf()),
        demo: false,
        port: 0,
        receiver_ports: vec![0],
        links: Vec::new(),
    };
    let (session, mut app) = boot(&args);
    app.create_untitled_note_and_open();
    app.detail_title = rune::TextEdit::new("Kept");
    app.detail_note = rune::TextEdit::new("why I saved it");
    app.detail_dirty = true;

    // What the quit hook does, in its order.
    app.save_unsaved_edits();
    app.persistence.clone().expect("a library").flush();
    session.shutdown();

    let (session, app) = boot(&args);
    let card = &app.library.cards[0];
    assert_eq!(card.title.as_deref(), Some("Kept"));
    assert_eq!(app.library.notes[&card.id], "why I saved it");
    session.shutdown();
}
