//! Bringing an exported library into this one, as `packages/library/src/storage/import-library.ts`
//! and `export-folder.ts` do. Whoever made the export is not trusted: every row is checked and
//! written out again to a database of our own, and only that one is joined to the library.

use crate::cards::{failed, strings, Reply};
use crate::database::{Library, Programs, SCHEMA_VERSION};
use crate::export::{entries, read_only, sha256_file};
use crate::files::Folder;
use crate::jobs::{enqueue, jobs_changed};
use crate::spaces::{smart_query, space_color};
use crate::text::{trim, url_key};
use crate::writes::{begin, invalid, is_safe_item_id, new_id, text};
use rusqlite::types::Value as Sql;
use rusqlite::{params, params_from_iter, Connection};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

fn words(error: io::Error) -> String {
    error.to_string()
}

fn is_plain_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|found| found.is_file())
}

/// A number as the manifest gives it, or one that nothing equals.
fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or(f64::NAN)
}

fn read_manifest(export: &Path) -> Result<Value, String> {
    let path = export.join("manifest.json");
    if !is_plain_file(&path) {
        return Err(invalid("the selected folder is missing manifest.json"));
    }
    let manifest: Value = serde_json::from_slice(&fs::read(path).map_err(words)?)
        .map_err(|_| invalid("the export's manifest.json cannot be read"))?;
    if manifest["format"] != "inkling-export" || number(&manifest["formatVersion"]) != 1.0 {
        return Err(invalid(
            "the selected folder is not a supported Inkling export",
        ));
    }
    if !(1.0..=SCHEMA_VERSION as f64).contains(&number(&manifest["schemaVersion"])) {
        return Err(invalid(
            "the export was created by an unsupported library version",
        ));
    }
    let listed = manifest["skippedAssets"].as_array().map_or(0, Vec::len);
    let skipped = match &manifest["counts"]["skippedAssets"] {
        Value::Null => listed as f64,
        counted => number(counted).max(listed as f64),
    };
    if skipped != 0.0 {
        return Err(invalid(&format!(
            "this export is incomplete: {skipped} asset files were skipped during export; create a complete export before restoring it"
        )));
    }
    Ok(manifest)
}

/// Every file under the export's assets, by its path there, and how many each item has.
fn collect(folder: &Path, name: &str, found: &mut Vec<String>) -> Result<(), String> {
    match fs::symlink_metadata(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(words(error)),
        Ok(kind) if !kind.is_dir() => {
            return Err(invalid("the export contains an unsafe asset directory"))
        }
        Ok(_) => {}
    }
    for entry in entries(folder).map_err(words)? {
        let path = format!("{name}/{}", entry.file_name().to_string_lossy());
        let kind = entry.file_type().map_err(words)?;
        if kind.is_symlink() {
            return Err(invalid(
                "the export contains a symbolic link in its asset files",
            ));
        } else if kind.is_dir() {
            collect(&entry.path(), &path, found)?;
        } else if kind.is_file() {
            found.push(path);
        } else {
            return Err(invalid("the export contains an unsupported asset file"));
        }
    }
    Ok(())
}

/// An asset's place in the export, reached without leaving the item's own folder.
fn asset(export: &Path, item: &str, path: &str) -> Result<PathBuf, String> {
    let parts: Vec<&str> = path.split('/').collect();
    let is_plain = |part: &&str| {
        !part.is_empty() && *part != "." && *part != ".." && !part.contains(['\\', ':'])
    };
    let ["assets", "items", owner, inside @ ..] = parts.as_slice() else {
        return Err(invalid(&format!(
            "the export contains an unsafe asset path for item {item}"
        )));
    };
    if *owner != item || inside.is_empty() || !inside.iter().all(is_plain) {
        return Err(invalid(&format!(
            "the export contains an unsafe asset path for item {item}"
        )));
    }
    let mut at = export.join("assets").join("items").join(item);
    for (index, part) in inside.iter().enumerate() {
        at.push(part);
        let found = fs::symlink_metadata(&at)
            .map_err(|_| invalid(&format!("the export is missing a referenced asset: {path}")))?;
        let is_last = index == inside.len() - 1;
        if (is_last && !found.is_file()) || (!is_last && !found.is_dir()) {
            return Err(invalid(&format!(
                "the export contains an unsafe or invalid asset: {path}"
            )));
        }
    }
    Ok(at)
}

/// What checking an item's files needs of its row.
struct Item {
    id: String,
    asset: Option<String>,
    thumbnail: Option<String>,
    byte_length: Option<f64>,
}

/// Checks every file the export names against the disk and the manifest's hashes. Answers how
/// many files had no hash to check.
fn verify(
    export: &Path,
    manifest: &Value,
    items: &[Item],
    files: &[String],
) -> Result<usize, String> {
    for item in items {
        for path in [&item.asset, &item.thumbnail].into_iter().flatten() {
            let at = asset(export, &item.id, path)?;
            if item.asset.as_ref() != Some(path) {
                continue;
            }
            if let Some(expected) = item.byte_length {
                if fs::metadata(at).map_err(words)?.len() as f64 != expected {
                    return Err(invalid(&format!(
                        "the export contains a damaged asset with an unexpected size: {path}"
                    )));
                }
            }
        }
    }
    if number(&manifest["counts"]["assetFiles"]) != files.len() as f64 {
        return Err(invalid(
            "the export manifest asset count does not match its files",
        ));
    }
    let Some(listed) = manifest["assetFiles"].as_array() else {
        return Ok(files.len());
    };
    let ids: HashSet<&str> = items.iter().map(|item| item.id.as_str()).collect();
    let mut known = HashSet::new();
    for entry in listed {
        let path = text(entry, "path").unwrap_or_default();
        let hash = text(entry, "sha256").unwrap_or_default();
        let owner = path.split('/').nth(2).unwrap_or_default();
        if !ids.contains(owner)
            || hash.len() != 64
            || !hash.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(invalid(
                "the export manifest contains an invalid asset entry",
            ));
        }
        let at = asset(export, owner, path)?;
        if fs::metadata(&at).map_err(words)?.len() as f64 != number(&entry["byteLength"])
            || !sha256_file(&at).map_err(words)?.eq_ignore_ascii_case(hash)
        {
            return Err(invalid(&format!(
                "the export contains a damaged asset: {path}"
            )));
        }
        if !known.insert(path) {
            return Err(invalid(
                "the export manifest contains a duplicate asset path",
            ));
        }
    }
    if listed.len() != files.len() || files.iter().any(|path| !known.contains(path.as_str())) {
        return Err(invalid(
            "the export manifest asset list does not match its files",
        ));
    }
    for path in items
        .iter()
        .flat_map(|item| [&item.asset, &item.thumbnail])
        .flatten()
    {
        if !known.contains(path.as_str()) {
            return Err(invalid(&format!(
                "the export manifest is missing an integrity record for asset: {path}"
            )));
        }
    }
    Ok(0)
}

fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(words)?;
    for entry in entries(from).map_err(words)? {
        let kind = entry.file_type().map_err(words)?;
        let to = to.join(entry.file_name());
        if kind.is_dir() {
            copy_folder(&entry.path(), &to)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), to).map_err(words)?;
        } else {
            return Err(invalid("the export contains an unsupported asset file"));
        }
    }
    Ok(())
}

const ITEM: &str = "id, kind, title, description, body, body_format, note, source_url,
  source_label, local_asset_path, thumbnail_path, ocr_text, metadata, created_at, updated_at,
  archived, favorite, url_key, content_hash, content_fingerprint";

fn copy_items(from: &Connection, to: &Connection) -> rusqlite::Result<Result<Vec<Item>, String>> {
    // Columns in the order of `ITEM`, so `url_key`, which is worked out here, has a place held.
    let sql = ITEM.replace("url_key", "NULL").replace(
        "metadata",
        "metadata, json_valid(metadata),
         CASE WHEN json_valid(metadata) THEN json_extract(metadata, '$.byteLength') END",
    );
    let mut read = from.prepare(&format!("SELECT {sql} FROM items ORDER BY created_at, id"))?;
    let marks = vec!["?"; 20].join(", ");
    let mut write = to.prepare(&format!("INSERT INTO items ({ITEM}) VALUES ({marks})"))?;
    let mut rows = read.query([])?;
    let mut items = Vec::new();
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        if !is_safe_item_id(&id) {
            return Ok(Err(invalid("the export contains an unsafe item id")));
        }
        if row.get::<_, Option<i64>>(13)? != Some(1) {
            return Ok(Err(invalid("the export contains invalid item metadata")));
        }
        let byte_length = match row.get::<_, Sql>(14)? {
            Sql::Null => None,
            Sql::Integer(bytes) => Some(bytes as f64),
            Sql::Real(bytes) => Some(bytes),
            Sql::Text(bytes) => Some(bytes.parse().unwrap_or(f64::NAN)),
            Sql::Blob(_) => Some(f64::NAN),
        };
        let mut values = (0..22)
            .filter(|column| !matches!(column, 13 | 14))
            .map(|column| row.get::<_, Sql>(column))
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (column, fallback) in [(4, ""), (5, "md"), (6, "")] {
            if values[column] == Sql::Null {
                values[column] = Sql::Text(fallback.into());
            }
        }
        let kind: String = row.get(1)?;
        let url = match &values[7] {
            Sql::Text(url) => url::Url::parse(trim(url))
                .ok()
                .filter(|url| matches!(url.scheme(), "http" | "https")),
            _ => None,
        };
        match url {
            None => values[7] = Sql::Null,
            Some(url) if !matches!(kind.as_str(), "note" | "quote") => {
                values[17] = Sql::Text(url_key(&url));
            }
            Some(_) => {}
        }
        for hash in &mut values[18..20] {
            let is_hash = matches!(hash, Sql::Text(hash) if hash.len() == 64
                && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
            if !is_hash {
                *hash = Sql::Null;
            }
        }
        write.execute(params_from_iter(values))?;
        items.push(Item {
            id,
            asset: row
                .get::<_, Option<String>>(9)?
                .filter(|path| !path.is_empty()),
            thumbnail: row
                .get::<_, Option<String>>(10)?
                .filter(|path| !path.is_empty()),
            byte_length,
        });
    }
    Ok(Ok(items))
}

fn space_query(query: &str) -> Result<String, String> {
    let query = serde_json::from_str::<Value>(query).unwrap_or_default();
    let fields = query
        .as_object()
        .ok_or_else(|| invalid("the export contains an invalid Space query"))?;
    // Older exports can carry a pin filter; it is accepted and dropped with pins.
    if fields
        .keys()
        .any(|field| !matches!(field.as_str(), "text" | "kind" | "favorite"))
    {
        return Err(invalid(
            "the export contains an unsupported Space query field",
        ));
    }
    Ok(smart_query(&query)?.to_string())
}

fn copy_spaces(from: &Connection, to: &Connection) -> rusqlite::Result<Result<usize, String>> {
    let mut read = from.prepare(
        "SELECT id, CAST(name AS TEXT), CAST(color AS TEXT), CAST(query AS TEXT), kind, created_at,
         updated_at FROM spaces ORDER BY position, created_at, id",
    )?;
    let mut write = to.prepare("INSERT INTO spaces VALUES (?, ?, ?, ?, ?, ?, ?)")?;
    let mut rows = read.query([])?;
    let mut count = 0;
    while let Some(row) = rows.next()? {
        let (id, name): (String, String) = (row.get(0)?, row.get(1)?);
        let (color, query): (Option<String>, String) = (row.get(2)?, row.get(3)?);
        let kind: String = row.get(4)?;
        if !is_safe_item_id(&id) {
            return Ok(Err(invalid("the export contains an invalid Space id")));
        }
        if trim(&name).is_empty() || name.len() > 80 {
            return Ok(Err(invalid("the export contains an invalid Space name")));
        }
        if kind != "smart" && kind != "regular" {
            return Ok(Err(invalid(
                "the export contains an unsupported Space kind",
            )));
        }
        let query = match space_query(&query) {
            Ok(query) => query,
            Err(reason) => return Ok(Err(reason)),
        };
        write.execute(params![
            id,
            name,
            space_color(color.as_deref()),
            query,
            kind,
            row.get::<_, Sql>(5)?,
            row.get::<_, Sql>(6)?
        ])?;
        count += 1;
    }
    Ok(Ok(count))
}

/// Rows that say which items are in which Spaces, or are no fingerprint, need only be whole.
fn copy_rest(from: &Connection, to: &Connection) -> rusqlite::Result<()> {
    for (table, columns, order) in [
        (
            "space_items",
            "space_id, item_id, added_at",
            "ORDER BY added_at, space_id, item_id",
        ),
        ("space_exclusions", "space_id, item_id, excluded_at", ""),
        (
            "item_image_fingerprints",
            "item_id, coarse, fingerprint",
            "WHERE typeof(coarse) = 'blob' AND length(coarse) = 192
             AND typeof(fingerprint) = 'blob' AND length(fingerprint) = 4096",
        ),
    ] {
        let mut read = from.prepare(&format!("SELECT {columns} FROM {table} {order}"))?;
        let mut write = to.prepare(&format!("INSERT INTO {table} VALUES (?, ?, ?)"))?;
        let mut rows = read.query([])?;
        while let Some(row) = rows.next()? {
            write.execute(params![
                row.get::<_, Sql>(0)?,
                row.get::<_, Sql>(1)?,
                row.get::<_, Sql>(2)?
            ])?;
        }
    }
    Ok(())
}

/// An export checked and copied beside the library, its files already in place.
struct Staged {
    /// Holds `ready.sqlite3`.
    stage: Folder,
    /// The files moved into the library. They go again unless its rows are saved.
    moved: HashMap<String, (Folder, usize)>,
    unverified: usize,
}

fn stage(
    export: &Path,
    database: &Path,
    assets: &Path,
    existing: &HashSet<String>,
    programs: &Programs,
) -> Result<Staged, String> {
    let manifest = read_manifest(export)?;
    let source = export.join("library.sqlite3");
    if !is_plain_file(&source) {
        return Err(invalid("library.sqlite3 must be a regular file"));
    }
    let schema = {
        let source = read_only(&source).map_err(failed)?;
        let schema: i64 = source
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(failed)?;
        if schema as f64 != number(&manifest["schemaVersion"]) {
            return Err(invalid("the export manifest does not match its database"));
        }
        let integrity: String = source
            .query_row("PRAGMA integrity_check(1)", [], |row| row.get(0))
            .map_err(failed)?;
        if integrity != "ok" {
            return Err(invalid("the export database failed its integrity check"));
        }
        schema
    };
    let beside = database.parent().unwrap_or(Path::new(""));
    let stage = Folder::new(beside.join(format!(".inkling-import-{}", new_id()?)));
    fs::create_dir(&stage.path).map_err(words)?;
    let copy = stage.path.join("library.sqlite3");
    fs::copy(&source, &copy).map_err(words)?;
    if schema < SCHEMA_VERSION {
        programs.migrate(&copy)?;
    }

    let from = read_only(&copy).map_err(failed)?;
    from.pragma_update(None, "trusted_schema", false)
        .map_err(failed)?;
    let ready = Connection::open(stage.path.join("ready.sqlite3")).map_err(failed)?;
    ready
        .execute_batch(&format!(
            "PRAGMA synchronous = OFF;
             CREATE TABLE items ({ITEM});
             CREATE TABLE spaces (id, name, color, query, kind, created_at, updated_at);
             CREATE TABLE space_items (space_id, item_id, added_at);
             CREATE TABLE space_exclusions (space_id, item_id, excluded_at);
             CREATE TABLE item_image_fingerprints (item_id, coarse, fingerprint);
             CREATE TABLE new_items (id PRIMARY KEY);
             CREATE TABLE new_spaces (id PRIMARY KEY);
             BEGIN;"
        ))
        .map_err(failed)?;
    let spaces = copy_spaces(&from, &ready).map_err(failed)??;
    let items = copy_items(&from, &ready).map_err(failed)??;
    if items.len() as f64 != number(&manifest["counts"]["items"])
        || spaces as f64 != number(&manifest["counts"]["spaces"])
    {
        return Err(invalid(
            "the export manifest counts do not match its database",
        ));
    }
    copy_rest(&from, &ready).map_err(failed)?;
    let any = |sql: &str| {
        ready
            .query_row(&format!("SELECT EXISTS ({sql})"), [], |row| {
                row.get::<_, bool>(0)
            })
            .map_err(failed)
    };
    if any(
        "SELECT 1 FROM space_items WHERE space_id NOT IN (SELECT id FROM spaces)
         OR item_id NOT IN (SELECT id FROM items)",
    )? {
        return Err(invalid("the export contains incomplete Space memberships"));
    }
    if any("SELECT 1 FROM space_exclusions
         WHERE space_id NOT IN (SELECT id FROM spaces WHERE kind = 'smart')
         OR item_id NOT IN (SELECT id FROM items)
         OR typeof(excluded_at) NOT IN ('integer', 'real')")?
    {
        return Err(invalid("the export contains invalid Space exclusions"));
    }
    ready.execute_batch("COMMIT").map_err(failed)?;
    drop((from, ready));

    let mut files = Vec::new();
    collect(
        &export.join("assets").join("items"),
        "assets/items",
        &mut files,
    )?;
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for path in &files {
        *counts
            .entry(path.split('/').nth(2).unwrap_or_default())
            .or_default() += 1;
    }
    let unverified = verify(export, &manifest, &items, &files)?;
    let staged = stage.path.join("assets");
    let items_folder = assets.join("items");
    fs::create_dir_all(&items_folder).map_err(words)?;
    let mut moved = HashMap::new();
    for item in items.iter().filter(|item| !existing.contains(&item.id)) {
        let from = export.join("assets").join("items").join(&item.id);
        if !fs::symlink_metadata(&from).is_ok_and(|found| found.is_dir()) {
            if item.asset.is_some() || item.thumbnail.is_some() {
                return Err(invalid(&format!(
                    "asset files for item {} could not be staged",
                    item.id
                )));
            }
            continue;
        }
        let to = items_folder.join(&item.id);
        if fs::symlink_metadata(&to).is_ok() {
            return Err(invalid(&format!(
                "asset files already exist for item {}; refusing to overwrite them",
                item.id
            )));
        }
        // Copied first and moved whole, so the library never holds half an item's files.
        let whole = staged.join(&item.id);
        copy_folder(&from, &whole)?;
        fs::rename(&whole, &to).map_err(words)?;
        let count = counts.get(item.id.as_str()).copied().unwrap_or(0);
        moved.insert(item.id.clone(), (Folder::new(to), count));
    }
    Ok(Staged {
        stage,
        moved,
        unverified,
    })
}

/// Adds what the library does not have yet, and says what it added and which items got jobs.
fn insert(library: &Library, staged: &Staged) -> Result<(Value, Vec<String>), String> {
    let transaction = begin(library)?;
    let run = |sql: &str| transaction.execute(sql, []).map_err(failed);
    let count = |sql: &str| {
        transaction
            .query_row(sql, [], |row| row.get::<_, u32>(0))
            .map(|count| count as usize)
            .map_err(failed)
    };
    run("INSERT INTO ready.new_items SELECT id FROM ready.items
         WHERE id NOT IN (SELECT id FROM main.items)")?;
    let added: HashSet<String> = strings(library, "SELECT id FROM ready.new_items", [])?
        .into_iter()
        .collect();
    if staged.moved.keys().any(|id| !added.contains(id)) {
        return Err("the active library changed while the export was being checked".into());
    }
    run(&format!(
        "INSERT INTO main.items ({ITEM}) SELECT {ITEM} FROM ready.items
         WHERE id IN (SELECT id FROM ready.new_items) ORDER BY rowid"
    ))?;
    let jobs = transaction
        .prepare(
            "SELECT id, kind, COALESCE(thumbnail_path, '') = '' FROM ready.items
             WHERE id IN (SELECT id FROM ready.new_items) ORDER BY rowid",
        )
        .and_then(|mut items| {
            items
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
                .collect::<rusqlite::Result<Vec<(String, String, bool)>>>()
        })
        .map_err(failed)?;
    for (id, kind, is_bare) in &jobs {
        // As on capture: a photo is found by its pixels before its text is read.
        let queued: &[&str] = match (kind.as_str(), is_bare) {
            ("image", true) => &["generate_embedding", "ocr_image", "image_thumbnail"],
            ("image", false) => &["generate_embedding", "ocr_image"],
            ("pdf", _) => &["ocr_pdf_page", "generate_embedding"],
            ("video", true) => &["video_poster", "generate_embedding"],
            _ => &["generate_embedding"],
        };
        for job in queued {
            enqueue(library, id, job)?;
        }
    }
    run(
        "INSERT OR IGNORE INTO main.item_image_fingerprints (item_id, coarse, fingerprint)
         SELECT item_id, coarse, fingerprint FROM ready.item_image_fingerprints
         WHERE item_id IN (SELECT id FROM ready.new_items)",
    )?;
    let new_spaces = run("INSERT INTO ready.new_spaces SELECT id FROM ready.spaces
         WHERE id NOT IN (SELECT id FROM main.spaces)")?;
    run(
        "INSERT INTO main.spaces (id, name, color, query, kind, position, created_at, updated_at)
         SELECT id, name, color, query, kind,
           (SELECT COALESCE(MAX(position), -1) FROM main.spaces) + ROW_NUMBER() OVER (ORDER BY rowid),
           created_at, updated_at
         FROM ready.spaces WHERE id IN (SELECT id FROM ready.new_spaces)",
    )?;
    for (table, at) in [
        ("space_items", "added_at"),
        ("space_exclusions", "excluded_at"),
    ] {
        run(&format!(
            "INSERT OR IGNORE INTO main.{table} (space_id, item_id, {at})
             SELECT space_id, item_id, {at} FROM ready.{table}
             WHERE space_id IN (SELECT id FROM ready.new_spaces) ORDER BY rowid"
        ))?;
    }
    let report = json!({
        "importedItems": added.len(),
        "skippedDuplicateItems": count("SELECT COUNT(*) FROM ready.items")? - added.len(),
        "importedSpaces": new_spaces,
        "skippedDuplicateSpaces": count("SELECT COUNT(*) FROM ready.spaces")? - new_spaces,
        "assetFiles": staged.moved.values().map(|(_, count)| count).sum::<usize>(),
        "unverifiedAssetFiles": staged.unverified,
    });
    transaction.commit().map_err(failed)?;
    Ok((report, jobs.into_iter().map(|(id, ..)| id).collect()))
}

pub async fn import(library: &Library, input: &Value) -> Reply {
    let export = fs::canonicalize(text(input, "exportDirectory").unwrap_or_default())
        .ok()
        .filter(|export| export.is_dir())
        .ok_or_else(|| invalid("choose an existing Inkling export folder"))?;
    let (database, assets) = (library.database_path.clone(), library.assets());
    if export.starts_with(fs::canonicalize(&assets).unwrap_or(assets.clone())) {
        return Err("choose an export folder outside inkling's asset store".into());
    }
    let existing = strings(library, "SELECT id FROM items", [])?
        .into_iter()
        .collect();
    let programs = library.programs.clone();
    let mut staged = tokio::task::spawn_blocking(move || {
        stage(&export, &database, &assets, &existing, &programs)
    })
    .await
    .map_err(|error| error.to_string())??;
    let ready = staged.stage.path.join("ready.sqlite3");
    library
        .connection
        .execute("ATTACH ?1 AS ready", [ready.to_string_lossy()])
        .map_err(failed)?;
    let inserted = insert(library, &staged);
    let detached = library.connection.execute("DETACH ready", []);
    let (report, ids) = inserted?;
    for (folder, _) in staged.moved.values_mut() {
        folder.is_kept = true;
    }
    detached.map_err(failed)?;
    for id in &ids {
        jobs_changed(library, id);
    }
    library.publish(json!({ "_tag": "LibraryReplaced" }));
    Ok(report)
}
