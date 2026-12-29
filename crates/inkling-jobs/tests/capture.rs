//! What happens to a saved file or link between the capture and a readable card.

use inkling_ai::HashingEmbedder;
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_fetch::FetchOptions;
use inkling_jobs::files::{NewFile, repair_file_notes, save_file};
use inkling_jobs::{JobContext, JobLane, JobRunner, Step};
use inkling_ocr::{OcrEngine, OcrError};
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput};
use inkling_protocol::{ItemRecord, JobStatus, LibraryChange, job_kind};
use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, watch};

/// Reads the same words from every picture, once its "model" has arrived.
#[derive(Debug, Default)]
struct FakeOcr {
    missing: AtomicBool,
}

impl OcrEngine for FakeOcr {
    fn recognize(&self, image_bytes: &[u8]) -> Result<String, OcrError> {
        if self.missing.load(Ordering::Relaxed) {
            return Err(OcrError::Unavailable("offline".to_owned()));
        }
        inkling_ocr::decode_for_ocr(image_bytes)?;
        Ok("Sourdough feeding schedule".to_owned())
    }
}

struct Library {
    _dir: TempDir,
    db: Arc<LibraryDb>,
    paths: Arc<LibraryPaths>,
    ocr: Arc<FakeOcr>,
    ctx: Arc<JobContext>,
}

async fn library() -> Library {
    let dir = tempfile::tempdir().expect("tempdir");
    let paths = Arc::new(LibraryPaths::new(dir.path()));
    paths.ensure_dirs().expect("dirs");
    let db = Arc::new(LibraryDb::open(paths.database()).await.expect("database"));
    let ocr = Arc::new(FakeOcr::default());
    let ctx = Arc::new(JobContext {
        db: Arc::clone(&db),
        paths: Arc::clone(&paths),
        embedder: Arc::new(HashingEmbedder::default()),
        ocr: Arc::clone(&ocr) as Arc<dyn OcrEngine>,
        fetch_options: FetchOptions {
            allow_private_ips: true,
            ..FetchOptions::default()
        },
    });
    Library {
        _dir: dir,
        db,
        paths,
        ocr,
        ctx,
    }
}

impl Library {
    async fn drain(&self) {
        let runner = JobRunner::new(Arc::clone(&self.ctx), 1, 1);
        for _ in 0..20 {
            if !runner.step_once().await {
                return;
            }
        }
        panic!("the jobs never ran out");
    }

    async fn item(&self, id: &str) -> ItemRecord {
        self.db.get_item(id).await.expect("read").expect("item")
    }
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(width, height)
        .write_to(&mut out, image::ImageFormat::Png)
        .expect("png");
    out.into_inner()
}

#[tokio::test]
async fn an_added_picture_is_an_image_card_with_a_thumbnail_and_its_words() {
    let library = library().await;
    let saved = save_file(
        &library.db,
        &library.paths,
        NewFile {
            name: "Été à la plage.png",
            mime_type: Some("image/png"),
            bytes: &png(1_200, 600),
            ..Default::default()
        },
    )
    .await
    .expect("save");

    // The card is right before any job runs.
    let detail = saved.detail;
    assert_eq!(detail.kind, "Image");
    assert_eq!(detail.title.as_deref(), Some("Été à la plage.png"));
    assert_eq!(detail.metadata["mediaWidth"], 1_200);
    let asset = detail.local_asset_path.expect("asset");
    assert_eq!(asset, format!("assets/items/{}/tlaplage.png", detail.id));
    library
        .paths
        .resolve_existing_asset(&asset)
        .expect("written");

    library.drain().await;
    let item = library.item(&detail.id).await;
    assert_eq!(item.detail.ocr_text, "Sourdough feeding schedule");
    assert!(item.detail.thumbnail_path.is_some());
    let found = library
        .db
        .search_text("sourdough", 10, false)
        .await
        .expect("search");
    assert_eq!(found.len(), 1);
}

fn epub_with_cover(cover: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    let mut add = |name: &str, bytes: &[u8]| {
        zip.start_file(name, options).expect("start");
        zip.write_all(bytes).expect("write");
    };
    add("mimetype", b"application/epub+zip");
    add(
        "META-INF/container.xml",
        br#"<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
            <rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles>
        </container>"#,
    );
    add(
        "content.opf",
        br#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
            <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
                <dc:title>The Quiet Coast</dc:title>
                <dc:creator>Ines Halvorsen</dc:creator>
            </metadata>
            <manifest>
                <item id="cover" href="cover.png" media-type="image/png" properties="cover-image"/>
                <item id="one" href="one.xhtml" media-type="application/xhtml+xml"/>
            </manifest>
            <spine><itemref idref="one"/></spine>
        </package>"#,
    );
    add("cover.png", cover);
    add(
        "one.xhtml",
        b"<html><body><p>Tide tables.</p></body></html>",
    );
    zip.finish().expect("finish").into_inner()
}

#[tokio::test]
async fn an_added_book_keeps_its_cover_and_is_found_by_its_author() {
    let library = library().await;
    let saved = save_file(
        &library.db,
        &library.paths,
        NewFile {
            name: "coast.epub",
            bytes: &epub_with_cover(&png(400, 600)),
            ..Default::default()
        },
    )
    .await
    .expect("save");

    library.drain().await;
    let item = library.item(&saved.detail.id).await;
    let cover = item.detail.thumbnail_path.expect("cover");
    library
        .paths
        .resolve_existing_asset(&cover)
        .expect("written");
    assert_eq!(item.detail.metadata["mediaWidth"], 400);
    assert_eq!(item.detail.metadata["mediaHeight"], 600);
    let found = library
        .db
        .search_text("halvorsen", 10, false)
        .await
        .expect("search");
    assert_eq!(found.len(), 1);
}

#[tokio::test]
async fn kinds_follow_the_file_and_an_upload_cannot_replace_its_thumbnail() {
    let library = library().await;
    for (name, kind, job) in [
        ("paper.PDF", "PDF", Some(job_kind::EXTRACT_PDF)),
        ("novel.epub", "Book", Some(job_kind::EXTRACT_EPUB)),
        ("clip.mp4", "Video", None),
        ("thumb.png", "Image", Some(job_kind::PROCESS_IMAGE)),
        ("data.bin", "File", None),
    ] {
        let saved = save_file(
            &library.db,
            &library.paths,
            NewFile {
                name,
                // Different bytes each, or they would be one file saved again.
                bytes: name.as_bytes(),
                ..Default::default()
            },
        )
        .await
        .expect("save");
        assert_eq!(saved.detail.kind, kind, "{name}");
        assert!(
            !saved
                .detail
                .local_asset_path
                .expect("asset")
                .ends_with("/thumb.png")
        );
        let jobs = library.db.jobs_for(&[saved.detail.id]).await.expect("jobs");
        match job {
            Some(job) => assert!(jobs.iter().any(|j| j.kind == job), "{name}"),
            None => assert_eq!(jobs.len(), 0, "{name}"),
        }
    }
}

#[tokio::test]
async fn a_missing_ocr_model_delays_reading_without_failing_it() {
    let library = library().await;
    library.ocr.missing.store(true, Ordering::Relaxed);
    let saved = save_file(
        &library.db,
        &library.paths,
        NewFile {
            name: "receipt.png",
            bytes: &png(40, 40),
            ..Default::default()
        },
    )
    .await
    .expect("save");

    let runner = JobRunner::new(Arc::clone(&library.ctx), 1, 1);
    assert_eq!(runner.step(JobLane::Fast).await, Step::Ran);
    for _ in 0..4 {
        assert_eq!(runner.step(JobLane::Ocr).await, Step::Waiting);
    }
    let ids = [saved.detail.id.clone()];
    let jobs = library.db.jobs_for(&ids).await.expect("jobs");
    let read = jobs
        .iter()
        .find(|j| j.kind == job_kind::OCR_IMAGE)
        .expect("ocr job");
    assert_eq!((read.status, read.retry_count), (JobStatus::Pending, 0));

    library.ocr.missing.store(false, Ordering::Relaxed);
    assert_eq!(runner.step(JobLane::Ocr).await, Step::Ran);
    assert_eq!(
        library.item(&saved.detail.id).await.detail.ocr_text,
        "Sourdough feeding schedule"
    );
}

#[tokio::test]
async fn empty_notes_left_by_added_files_become_those_files_again() {
    let library = library().await;
    let note = async |title: &str, body: &str| {
        library
            .db
            .create_note(CreateNoteInput {
                title: Some(title.to_owned()),
                body: body.to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("note")
            .detail
            .id
    };
    // As the screenshot and agent paths left it: a file, and no path to it.
    let unlinked = note("shot.png", "").await;
    let directory = library.paths.item_assets_dir(&unlinked).expect("dir");
    std::fs::create_dir_all(&directory).expect("mkdir");
    std::fs::write(directory.join("shot.png"), png(20, 10)).expect("write");
    // Notes that are only a title, or that say something, are left alone.
    let title_only = note("Remember", "").await;
    let written = note("Plan", "Buy flour").await;

    let repaired = repair_file_notes(&library.db, &library.paths)
        .await
        .expect("repair");
    assert_eq!(repaired, std::slice::from_ref(&unlinked));
    let item = library.item(&unlinked).await;
    assert_eq!(item.detail.kind, "Image");
    assert_eq!(item.detail.title.as_deref(), Some("shot.png"));
    for id in [title_only, written] {
        assert_eq!(library.item(&id).await.detail.kind, "Note");
    }
    let again = repair_file_notes(&library.db, &library.paths)
        .await
        .expect("again");
    assert_eq!(again, Vec::<String>::new());
}

/// Serves a page, its picture, and nothing else.
async fn site() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let address = format!("http://{}", listener.local_addr().expect("address"));
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let mut request = [0_u8; 2_048];
            let read = socket.read(&mut request).await.unwrap_or(0);
            let request = String::from_utf8_lossy(&request[..read]).into_owned();
            let (kind, body) = if request.starts_with("GET /photo") {
                ("image/png", png(300, 200))
            } else {
                let page = r#"<html><head><title>Starter care</title>
                    <meta property="og:image" content="/photo"></head>
                    <body><article><p>Feed the starter every morning.</p>
                    <script>alert(1)</script></article></body></html>"#;
                ("text/html; charset=utf-8", page.as_bytes().to_vec())
            };
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = socket.write_all(head.as_bytes()).await;
            let _ = socket.write_all(&body).await;
        }
    });
    address
}

async fn link(library: &Library, url: String) -> String {
    library
        .db
        .capture_url(CaptureUrlInput {
            source_url: url,
            capture_source: Some("extension".to_owned()),
            title: None,
        })
        .await
        .expect("capture")
        .detail
        .id
}

#[tokio::test]
async fn any_saved_link_is_read_with_a_reader_view_and_a_local_picture() {
    let library = library().await;
    let id = link(&library, format!("{}/post", site().await)).await;
    library.drain().await;

    let item = library.item(&id).await;
    assert_eq!(item.detail.title.as_deref(), Some("Starter care"));
    assert!(item.detail.body.contains("Feed the starter"));
    assert!(item.detail.thumbnail_path.is_some());
    let html = library
        .db
        .get_article_html(&id)
        .await
        .expect("html")
        .expect("reader view");
    assert!(html.contains("Feed the starter"));
    assert!(!html.contains("alert"));
}

#[tokio::test]
async fn a_link_to_a_picture_is_kept_and_read_as_a_picture() {
    let library = library().await;
    let id = link(&library, format!("{}/photo", site().await)).await;
    library.drain().await;

    let item = library.item(&id).await;
    assert_eq!(item.detail.kind, "Image");
    assert_eq!(item.detail.body, "");
    assert_eq!(item.detail.ocr_text, "Sourdough feeding schedule");
    let asset = item.detail.local_asset_path.expect("asset");
    assert!(asset.ends_with("/photo.png"), "{asset}");
    assert!(item.detail.thumbnail_path.is_some());
}

#[tokio::test]
async fn the_running_workers_announce_what_their_jobs_change() {
    let library = library().await;
    let saved = save_file(
        &library.db,
        &library.paths,
        NewFile {
            name: "a.png",
            bytes: &png(40, 40),
            ..Default::default()
        },
    )
    .await
    .expect("save");
    let (changes, mut heard) = broadcast::channel(64);
    let (stop, stopping) = watch::channel(false);
    let workers = Arc::new(JobRunner::new(Arc::clone(&library.ctx), 2, 1).with_changes(changes))
        .spawn(stopping);

    let mut item_changes = 0;
    while item_changes < 2 {
        let change = tokio::time::timeout(std::time::Duration::from_secs(10), heard.recv())
            .await
            .expect("an announcement")
            .expect("channel");
        if let LibraryChange::ItemsChanged { ids } = change {
            assert_eq!(ids, std::slice::from_ref(&saved.detail.id));
            item_changes += 1;
        }
    }
    stop.send(true).expect("stop");
    workers.await.expect("workers stop");
}
