//! Reads the library the Electron app (0.1.x) kept: `library.sqlite3` beside `assets/`.
//! The same database is inside every export that app made.
//!
//! The earlier folder is only ever read. It stays as it was, so nothing is lost if
//! bringing it over goes wrong.

use crate::SyncError;
use crate::backup::{
    ExportManifest, ExportedColor, ExportedItem, ExportedMember, ExportedSpace, apply,
    normalize_space_color_str,
};
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_db::entities::item;
use inkling_protocol::{ImportReport, ItemKind, job_kind};
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, DbBackend, EntityTrait, QueryFilter,
    QueryResult, QuerySelect, Statement,
};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The earlier app's database. This app's is `library.sqlite`.
pub const EARLIER_DATABASE: &str = "library.sqlite3";

fn adopted_key(database: &Path) -> String {
    format!("adopted:{}", database.display())
}

/// The database in `folder`, if it is an earlier library that has not been brought over.
async fn waiting_database(db: &LibraryDb, folder: &Path) -> Result<Option<PathBuf>, SyncError> {
    let database = folder.join(EARLIER_DATABASE);
    if !database.is_file() || db.get_setting(&adopted_key(&database)).await?.is_some() {
        return Ok(None);
    }
    Ok(Some(database))
}

/// Whether `folder` holds an earlier library still to be brought over.
pub async fn has_earlier_library(db: &LibraryDb, folder: &Path) -> Result<bool, SyncError> {
    Ok(waiting_database(db, folder).await?.is_some())
}

/// Brings the earlier library in `folder` into `db`, once. Anything already here stays.
/// A run that fails or is stopped by `progress` starts again next time and finishes.
pub async fn adopt_earlier_library(
    db: &LibraryDb,
    paths: &LibraryPaths,
    folder: &Path,
    mut progress: impl FnMut(u64) -> bool + Send,
) -> Result<Option<ImportReport>, SyncError> {
    let Some(database) = waiting_database(db, folder).await? else {
        return Ok(None);
    };
    let manifest = read_earlier_library(paths, &database).await?;
    let mut stopped = false;
    let report = apply(db, paths, &folder.join("assets"), manifest, |done| {
        stopped = !progress(done);
        !stopped
    })
    .await?;
    if !stopped {
        db.set_setting(&adopted_key(&database), "1").await?;
    }
    Ok(Some(report))
}

struct StageDirGuard(PathBuf);

impl Drop for StageDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Reads an earlier database from a private copy, so the original is never opened
/// for writing.
pub(crate) async fn read_earlier_library(
    paths: &LibraryPaths,
    database: &Path,
) -> Result<ExportManifest, SyncError> {
    static STAGES: AtomicU64 = AtomicU64::new(0);
    let stage = paths.root().join(format!(
        ".earlier-{}-{}",
        std::process::id(),
        STAGES.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&stage);
    std::fs::create_dir_all(&stage)?;
    let _guard = StageDirGuard(stage.clone());
    let copy = stage.join(EARLIER_DATABASE);
    inkling_db::snapshot_database(database, &copy).await?;
    let conn = inkling_db::open_read_only(&copy).await?;
    let manifest = read(&conn).await;
    conn.close().await?;
    manifest
}

async fn rows(conn: &DatabaseConnection, sql: &str) -> Result<Vec<QueryResult>, SyncError> {
    Ok(conn
        .query_all_raw(Statement::from_string(DbBackend::Sqlite, sql.to_owned()))
        .await?)
}

// Older schema versions lack some tables and columns, so each is read only if present.
fn text(row: &QueryResult, column: &str) -> Option<String> {
    row.try_get::<Option<String>>("", column).ok().flatten()
}

fn integer(row: &QueryResult, column: &str) -> i64 {
    row.try_get::<Option<i64>>("", column)
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// The earlier app stored kinds in lowercase, and a saved link as `url`.
fn current_kind(stored: &str) -> ItemKind {
    if stored.eq_ignore_ascii_case("url") {
        ItemKind::Article
    } else if stored.eq_ignore_ascii_case("embed") {
        ItemKind::Video
    } else if stored.eq_ignore_ascii_case("tweet") {
        ItemKind::Post
    } else {
        ItemKind::parse(stored).unwrap_or(ItemKind::Note)
    }
}

/// The card the earlier app showed for a link it stored as a plain one: a post on X, told
/// by the details kept with it, or a video, told by its address.
fn link_kind(source_url: Option<&str>, metadata: &Map<String, Value>) -> Option<ItemKind> {
    if let Some(social) = metadata.get("social") {
        let kept = |key: &str| social[key].as_str().is_some_and(|value| !value.is_empty());
        if social["provider"] == "x" && kept("postUrl") && kept("postId") {
            return Some(ItemKind::Post);
        }
    }
    let address = url::Url::parse(source_url?).ok()?;
    (inkling_ingest::classify_url(&address) == ItemKind::Video).then_some(ItemKind::Video)
}

/// Gives every link that was brought over as a plain article the card [`link_kind`] finds
/// for it. Only the kind changes, so it is safe to run again.
pub(crate) async fn restore_link_kinds(db: &LibraryDb) -> Result<(), SyncError> {
    let links: Vec<(String, Option<String>, String)> = item::Entity::find()
        .select_only()
        .columns([
            item::Column::Id,
            item::Column::SourceUrl,
            item::Column::Metadata,
        ])
        .filter(item::Column::Kind.eq(ItemKind::Article.as_str()))
        .filter(item::Column::SourceUrl.is_not_null())
        .into_tuple()
        .all(db.conn())
        .await?;
    for (id, source_url, metadata) in links {
        let metadata = serde_json::from_str(&metadata).unwrap_or_default();
        if let Some(kind) = link_kind(source_url.as_deref(), &metadata) {
            db.set_link_kind(&id, kind).await?;
        }
    }
    Ok(())
}

/// Repairs, once, a library that an earlier release brought posts and videos into as
/// plain articles.
pub async fn repair_earlier_link_kinds(db: &LibraryDb) -> Result<(), SyncError> {
    const DONE: &str = "repaired:earlier-link-kinds";
    if db.get_setting(DONE).await?.is_none() {
        restore_link_kinds(db).await?;
        db.set_setting(DONE, "1").await?;
    }
    Ok(())
}

/// Moves an earlier item's metadata to the names this app reads. The saved page was
/// `html`; it is sanitized again on the way in, like any fetched HTML.
fn current_metadata(metadata: &mut Map<String, Value>, source_url: Option<&str>) {
    let Some(html) = metadata.get("html").and_then(Value::as_str) else {
        return;
    };
    if html.trim().is_empty() {
        metadata.remove("html");
        return;
    }
    let base = source_url.and_then(|raw| url::Url::parse(raw).ok());
    let clean = inkling_ingest::sanitize_article_html(html, base.as_ref());
    // A page too large to sanitize comes back empty; keep what was saved.
    if !clean.is_empty() {
        metadata.remove("html");
        metadata.insert("articleHtml".to_owned(), clean.into());
    }
}

/// The words of an item, where the earlier app kept them in metadata or the description.
fn words(kind: ItemKind, metadata: &Map<String, Value>, description: Option<&str>) -> String {
    if kind == ItemKind::Note {
        return description.unwrap_or_default().to_owned();
    }
    ["extractedText", "quoteText", "text"]
        .iter()
        .find_map(|key| {
            metadata
                .get(*key)?
                .as_str()
                .filter(|t| !t.trim().is_empty())
        })
        .unwrap_or_default()
        .to_owned()
}

fn item(row: &QueryResult) -> ExportedItem {
    let mut kind = current_kind(&text(row, "kind").unwrap_or_default());
    let source_url = text(row, "source_url").filter(|raw| {
        url::Url::parse(raw).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
    });
    let description = text(row, "description");
    let raw_metadata = text(row, "metadata").unwrap_or_default();
    let mut body = text(row, "body").unwrap_or_default();
    let metadata = match serde_json::from_str::<Map<String, Value>>(&raw_metadata) {
        Ok(mut metadata) => {
            current_metadata(&mut metadata, source_url.as_deref());
            if kind == ItemKind::Article {
                kind = link_kind(source_url.as_deref(), &metadata).unwrap_or(kind);
            }
            // What the earlier app matched a file by, so that it is not saved twice.
            if let Some(hash) = text(row, "content_hash") {
                metadata
                    .entry(inkling_db::repo::items::CONTENT_HASH)
                    .or_insert(hash.into());
            }
            if body.trim().is_empty() {
                body = words(kind, &metadata, description.as_deref());
            }
            Value::Object(metadata).to_string()
        }
        Err(_) => "{}".to_owned(),
    };
    ExportedItem {
        id: text(row, "id").unwrap_or_default(),
        kind: kind.as_str().to_owned(),
        title: text(row, "title"),
        description,
        body,
        body_format: text(row, "body_format")
            .filter(|format| !format.is_empty())
            .unwrap_or_else(|| "md".to_owned()),
        note: text(row, "note").unwrap_or_default(),
        source_url,
        source_label: text(row, "source_label"),
        local_asset_path: text(row, "local_asset_path").filter(|path| is_asset(path)),
        thumbnail_path: text(row, "thumbnail_path").filter(|path| is_asset(path)),
        ocr_text: text(row, "ocr_text").unwrap_or_default(),
        metadata,
        created_at: integer(row, "created_at"),
        updated_at: integer(row, "updated_at"),
        archived: i32::from(integer(row, "archived") != 0),
        favorite: i32::from(integer(row, "favorite") != 0),
    }
}

/// A damaged path costs the item that one file, never the whole library.
fn is_asset(path: &str) -> bool {
    crate::validate_archive_entry_path(path).is_ok_and(|safe| safe.starts_with("assets/"))
}

fn space(row: &QueryResult) -> ExportedSpace {
    let mut query: Map<String, Value> = text(row, "query")
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    query.retain(|key, value| matches!(key.as_str(), "text" | "kind") && value.is_string());
    if let Some(kind) = query.get("kind").and_then(Value::as_str) {
        let kind = current_kind(kind).as_str();
        query.insert("kind".to_owned(), kind.into());
    }
    ExportedSpace {
        id: text(row, "id").unwrap_or_default(),
        name: text(row, "name").unwrap_or_default(),
        color: normalize_space_color_str(&text(row, "color").unwrap_or_default()).to_owned(),
        query: Value::Object(query).to_string(),
        kind: text(row, "kind").unwrap_or_else(|| "smart".to_owned()),
        position: integer(row, "position"),
        created_at: integer(row, "created_at"),
        updated_at: integer(row, "updated_at"),
    }
}

/// The job this app runs in place of one the earlier app had not finished.
fn current_job(stored: &str) -> Option<&'static str> {
    match stored {
        "enrich_url" => Some(job_kind::EXTRACT_URL),
        "article_images" => Some(job_kind::ARTICLE_IMAGES),
        "image_thumbnail" => Some(job_kind::PROCESS_IMAGE),
        "ocr_image" => Some(job_kind::OCR_IMAGE),
        "pdf_thumbnail" | "ocr_pdf_page" => Some(job_kind::EXTRACT_PDF),
        _ => None,
    }
}

async fn read(conn: &DatabaseConnection) -> Result<ExportManifest, SyncError> {
    let tables: HashSet<String> = rows(conn, "SELECT name FROM sqlite_master WHERE type = 'table'")
        .await?
        .iter()
        .filter_map(|row| text(row, "name"))
        .collect();
    if !tables.contains("items") {
        return Err(SyncError::InvalidArchive(
            "that database is not an inkling library".to_owned(),
        ));
    }
    let mut manifest = ExportManifest {
        version: 1,
        items: rows(conn, "SELECT * FROM items")
            .await?
            .iter()
            .map(item)
            .collect(),
        ..ExportManifest::default()
    };
    if tables.contains("spaces") {
        manifest.spaces = rows(conn, "SELECT * FROM spaces")
            .await?
            .iter()
            .map(space)
            .collect();
    }
    for (table, at, members) in [
        ("space_items", "added_at", &mut manifest.space_items),
        (
            "space_exclusions",
            "excluded_at",
            &mut manifest.space_exclusions,
        ),
    ] {
        if tables.contains(table) {
            *members = rows(conn, &format!("SELECT * FROM {table}"))
                .await?
                .iter()
                .map(|row| ExportedMember {
                    space_id: text(row, "space_id").unwrap_or_default(),
                    item_id: text(row, "item_id").unwrap_or_default(),
                    at: integer(row, at),
                })
                .collect();
        }
    }
    if tables.contains("item_colors") {
        manifest.colors = rows(conn, "SELECT * FROM item_colors")
            .await?
            .iter()
            .map(|row| ExportedColor {
                item_id: text(row, "item_id").unwrap_or_default(),
                family: text(row, "family").unwrap_or_default(),
                coverage: row.try_get("", "coverage").unwrap_or_default(),
            })
            .collect();
    }
    if tables.contains("jobs") {
        manifest.unfinished = rows(
            conn,
            "SELECT item_id, kind FROM jobs WHERE status IN ('pending', 'processing')",
        )
        .await?
        .iter()
        .filter_map(|row| Some((text(row, "item_id")?, current_job(&text(row, "kind")?)?)))
        .collect();
    }
    // A picture with no thumbnail still needs one, whatever the old queue said.
    for row in &manifest.items {
        if row.kind == ItemKind::Image.as_str() && row.thumbnail_path.is_none() {
            manifest
                .unfinished
                .push((row.id.clone(), job_kind::PROCESS_IMAGE));
        }
    }
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{export_library, import_library};
    use sea_orm::{ConnectOptions, Database, QueryOrder};
    use std::fs;
    use tempfile::{TempDir, tempdir};

    /// A folder as the earlier app left it: its database and one picture.
    async fn earlier_folder() -> TempDir {
        let folder = tempdir().expect("folder");
        let database = folder.path().join(EARLIER_DATABASE);
        let conn = Database::connect(ConnectOptions::new(format!(
            "sqlite://{}?mode=rwc",
            database.display()
        )))
        .await
        .expect("open");
        conn.execute_unprepared(include_str!("../fixtures/earlier-library.sql"))
            .await
            .expect("fixture");
        conn.close().await.expect("close");
        let item = folder.path().join("assets/items/image-1");
        fs::create_dir_all(&item).expect("assets");
        fs::write(item.join("shot.png"), b"picture").expect("picture");
        folder
    }

    async fn new_library() -> (TempDir, LibraryDb, LibraryPaths) {
        let root = tempdir().expect("root");
        let paths = LibraryPaths::new(root.path());
        paths.ensure_dirs().expect("dirs");
        let db = LibraryDb::open(paths.database()).await.expect("db");
        (root, db, paths)
    }

    async fn count(db: &LibraryDb, sql: &str) -> i64 {
        integer(&rows(db.conn(), sql).await.expect("count")[0], "n")
    }

    /// What every way of bringing the fixture in has to end with.
    async fn assert_brought_over(db: &LibraryDb, paths: &LibraryPaths) {
        let note = db
            .get_item("note-1")
            .await
            .expect("get")
            .expect("note")
            .detail;
        assert_eq!(note.kind, "Note");
        assert_eq!(note.body, "# Sourdough\n\nFeed the starter daily.");
        let quote = db
            .get_item("quote-1")
            .await
            .expect("get")
            .expect("quote")
            .detail;
        assert_eq!(quote.body, "Stay curious.");
        let link = db
            .get_item("url-1")
            .await
            .expect("get")
            .expect("link")
            .detail;
        assert_eq!(link.kind, "Article");
        assert_eq!(link.body, "Readable words about marmalade.");
        assert!(!link.metadata.contains_key("html"));
        let html = db
            .get_article_html("url-1")
            .await
            .expect("get")
            .expect("article");
        assert!(html.contains("marmalade"));
        assert!(!html.contains("script") && !html.contains("onclick"));
        let binned = db
            .get_item("binned-1")
            .await
            .expect("get")
            .expect("binned")
            .detail;
        assert!(binned.archived);

        let picture = paths.assets_dir().join("items/image-1/shot.png");
        assert_eq!(fs::read(picture).expect("copied"), b"picture");

        let spaces = db.list_spaces().await.expect("spaces");
        let names: Vec<&str> = spaces.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Keepers", "Pictures"]);
        // Still a Trail, with what it searches for, until it is made a Pile.
        let trails = db.trails().await.expect("trails");
        assert_eq!(trails.len(), 1);
        assert_eq!(trails[0].id, spaces[1].id);
        assert_eq!(trails[0].query.kind.as_deref(), Some("Image"));
        for (sql, expected) in [
            ("SELECT COUNT(*) AS n FROM space_items", 2),
            ("SELECT COUNT(*) AS n FROM space_exclusions", 1),
            ("SELECT COUNT(*) AS n FROM item_colors", 1),
            (
                "SELECT COUNT(*) AS n FROM jobs WHERE item_id = 'url-1' AND kind = 'extract-url'",
                1,
            ),
            (
                "SELECT COUNT(*) AS n FROM jobs WHERE item_id = 'image-1' AND kind = 'process-image'",
                1,
            ),
            (
                "SELECT COUNT(*) AS n FROM items_fts WHERE items_fts MATCH 'marmalade'",
                1,
            ),
        ] {
            assert_eq!(count(db, sql).await, expected, "{sql}");
        }
    }

    #[tokio::test]
    async fn adopts_an_earlier_library_once_and_leaves_it_as_it_was() {
        let folder = earlier_folder().await;
        let database = folder.path().join(EARLIER_DATABASE);
        let before = fs::read(&database).expect("before");
        let (_root, db, paths) = new_library().await;
        assert!(has_earlier_library(&db, folder.path()).await.expect("look"));

        let report = adopt_earlier_library(&db, &paths, folder.path(), |_| true)
            .await
            .expect("adopt")
            .expect("something to adopt");
        assert_eq!(report.imported_items, 5);
        assert_eq!(report.imported_spaces, 2);
        assert_eq!(report.asset_files, 1);
        assert_brought_over(&db, &paths).await;
        assert_eq!(fs::read(&database).expect("after"), before);
        assert!(
            folder
                .path()
                .join("assets/items/image-1/shot.png")
                .is_file()
        );

        // A later launch does not bring back what has since been deleted.
        db.delete_item("note-1").await.expect("delete");
        assert!(!has_earlier_library(&db, folder.path()).await.expect("look"));
        let again = adopt_earlier_library(&db, &paths, folder.path(), |_| true)
            .await
            .expect("again");
        assert!(again.is_none());
        assert!(db.get_item("note-1").await.expect("get").is_none());
    }

    #[tokio::test]
    async fn restores_the_earlier_apps_exports_and_its_library_folder() {
        // Its export held the same database and assets, plus a manifest naming the format.
        let export = earlier_folder().await;
        fs::write(
            export.path().join("manifest.json"),
            r#"{"format":"inkling-export","formatVersion":1}"#,
        )
        .expect("manifest");
        let bare = earlier_folder().await;

        for folder in [export.path(), bare.path()] {
            let (_root, db, paths) = new_library().await;
            let report = import_library(&db, &paths, folder).await.expect("restore");
            assert_eq!(report.imported_items, 5);
            assert_brought_over(&db, &paths).await;
        }

        let empty = tempdir().expect("empty");
        let (_root, db, paths) = new_library().await;
        assert!(matches!(
            import_library(&db, &paths, empty.path()).await,
            Err(SyncError::InvalidArchive(_))
        ));
    }

    #[tokio::test]
    async fn a_restore_brings_files_and_members_back() {
        let folder = earlier_folder().await;
        let (_root, db, paths) = new_library().await;
        adopt_earlier_library(&db, &paths, folder.path(), |_| true)
            .await
            .expect("adopt");
        let destination = tempdir().expect("destination");
        let exported = export_library(&db, &paths, destination.path(), 0)
            .await
            .expect("export");

        let (_root, restored, restored_paths) = new_library().await;
        let report = import_library(&restored, &restored_paths, Path::new(&exported.directory))
            .await
            .expect("restore");
        assert_eq!(report.asset_files, 1);
        assert_eq!(
            count(&restored, "SELECT COUNT(*) AS n FROM space_items").await,
            2
        );

        // What a restore by 0.2.0 or 0.2.1 left: the rows, no files, empty Piles.
        fs::remove_dir_all(restored_paths.assets_dir().join("items")).expect("lose files");
        restored
            .conn()
            .execute_unprepared("DELETE FROM space_items")
            .await
            .expect("empty the Pile");
        let repair = import_library(&restored, &restored_paths, Path::new(&exported.directory))
            .await
            .expect("repair");
        assert_eq!(repair.imported_items, 0);
        assert_eq!(repair.asset_files, 1);
        assert_eq!(
            count(&restored, "SELECT COUNT(*) AS n FROM space_items").await,
            2
        );
    }

    async fn kinds(db: &LibraryDb) -> Vec<(String, String)> {
        item::Entity::find()
            .select_only()
            .columns([item::Column::Id, item::Column::Kind])
            .filter(item::Column::Id.is_in(["article", "post", "video"]))
            .order_by_asc(item::Column::Id)
            .into_tuple()
            .all(db.conn())
            .await
            .expect("kinds")
    }

    /// The earlier app stored a post on X, a video page and an article all as `url`, and
    /// told them apart when it drew them.
    #[tokio::test]
    async fn saved_posts_and_videos_arrive_with_their_own_cards() {
        let folder = earlier_folder().await;
        let database = folder.path().join(EARLIER_DATABASE);
        let conn = Database::connect(format!("sqlite://{}", database.display()))
            .await
            .expect("open");
        conn.execute_unprepared(
            r#"INSERT INTO items (id, kind, title, source_url, metadata, created_at, updated_at)
               VALUES
               ('post', 'url', 'A post', 'https://x.com/nasa/status/1',
                '{"social":{"provider":"x","postUrl":"https://x.com/nasa/status/1","postId":"1"}}',
                1, 1),
               ('video', 'url', 'A video', 'https://youtu.be/dQw4w9WgXcQ', '{}', 1, 1),
               ('article', 'url', 'An article', 'https://example.com/a', '{}', 1, 1)"#,
        )
        .await
        .expect("links");
        conn.close().await.expect("close");
        let expected = [("article", "Article"), ("post", "Post"), ("video", "Video")]
            .map(|(id, kind)| (id.to_owned(), kind.to_owned()));

        let (_root, db, paths) = new_library().await;
        adopt_earlier_library(&db, &paths, folder.path(), |_| true)
            .await
            .expect("adopt");
        assert_eq!(kinds(&db).await, expected);

        // What an earlier release left behind is put right on the next launch.
        db.conn()
            .execute_unprepared("UPDATE items SET kind = 'Article'")
            .await
            .expect("as it was brought over");
        repair_earlier_link_kinds(&db).await.expect("repair");
        assert_eq!(kinds(&db).await, expected);
    }
}
