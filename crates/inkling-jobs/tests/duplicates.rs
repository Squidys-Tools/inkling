//! Saving something the library already has adds nothing.

use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_jobs::files::{NewFile, save_file};
use inkling_protocol::CapturedItem;
use inkling_protocol::rpc::{CaptureUrlInput, CreateQuoteInput};

/// A small picture whose look depends on `shade`, encoded as `format`.
fn picture(shade: u8, format: image::ImageFormat) -> Vec<u8> {
    let pixels = image::RgbImage::from_fn(96, 64, |x, y| {
        image::Rgb([
            shade,
            u8::try_from(x * 2).unwrap_or(0),
            u8::try_from(y * 3).unwrap_or(0),
        ])
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(pixels)
        .write_to(&mut bytes, format)
        .expect("encode");
    bytes.into_inner()
}

async fn save(db: &LibraryDb, paths: &LibraryPaths, name: &str, bytes: &[u8]) -> CapturedItem {
    let file = NewFile {
        name,
        bytes,
        ..NewFile::default()
    };
    save_file(db, paths, file).await.expect("save")
}

async fn link(db: &LibraryDb, url: &str) -> CapturedItem {
    db.capture_url(CaptureUrlInput {
        source_url: url.to_owned(),
        capture_source: None,
        title: None,
    })
    .await
    .expect("capture")
}

#[tokio::test]
async fn a_file_or_a_copy_of_a_picture_is_saved_once() {
    let folder = tempfile::tempdir().expect("folder");
    let paths = LibraryPaths::new(folder.path());
    let db = LibraryDb::open(paths.database()).await.expect("db");

    let png = picture(40, image::ImageFormat::Png);
    let first = save(&db, &paths, "a.png", &png).await;
    assert!(!first.existing);
    let again = save(&db, &paths, "b.png", &png).await;
    assert!(again.existing);
    assert_eq!(again.detail.id, first.detail.id);
    assert_eq!(again.detail.title.as_deref(), Some("a.png"));

    let jpeg = picture(40, image::ImageFormat::Jpeg);
    assert_eq!(
        save(&db, &paths, "c.jpg", &jpeg).await.detail.id,
        first.detail.id
    );
    let recoloured = picture(220, image::ImageFormat::Png);
    assert!(!save(&db, &paths, "d.png", &recoloured).await.existing);

    let text = save(&db, &paths, "list.txt", b"oat milk").await;
    assert!(!text.existing);
    db.set_archived(&text.detail.id, true).await.expect("trash");
    let back = save(&db, &paths, "list.txt", b"oat milk").await;
    assert_eq!(back.detail.id, text.detail.id);
    assert!(!back.detail.archived);
}

#[tokio::test]
async fn a_page_is_saved_once_however_its_address_is_written() {
    let db = LibraryDb::open_in_memory().await.expect("db");
    db.create_quote(CreateQuoteInput {
        body: "Stay curious.".to_owned(),
        attribution: None,
        source_url: Some("https://example.com/essay".to_owned()),
        metadata: None,
        sample: None,
    })
    .await
    .expect("quote");

    let first = link(&db, "https://example.com/essay?b=2&a=1").await;
    assert!(!first.existing, "a quote from a page is not the page");
    let again = link(&db, "http://Example.com/essay/?a=1&utm_source=x&b=2#top").await;
    assert!(again.existing);
    assert_eq!(again.detail.id, first.detail.id);
    assert!(
        !link(&db, "https://example.com/essay?a=2&b=2")
            .await
            .existing
    );
}
