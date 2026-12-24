//! Exporting the library to a folder, as `packages/library/src/storage/export-library.ts` does,
//! and how much disk it takes.

use crate::cards::{failed, Reply};
use crate::database::Library;
use crate::files::Folder;
use crate::text::read_json;
use crate::writes::{invalid, is_safe_item_id, now, text};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut part = vec![0; 128 * 1024];
    loop {
        match file.read(&mut part)? {
            0 => break,
            length => hash.update(&part[..length]),
        }
    }
    Ok(hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// A folder's entries by name, so two exports of one library list the same files alike.
pub fn entries(folder: &Path) -> io::Result<Vec<fs::DirEntry>> {
    let mut entries = fs::read_dir(folder)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    Ok(entries)
}

#[derive(Default)]
struct Copied {
    files: Vec<Value>,
    skipped: Vec<Value>,
    bytes: u64,
}

fn copy_file(from: &Path, to: &Path) -> io::Result<(u64, String)> {
    let mut partial = to.as_os_str().to_owned();
    partial.push(".inkling-export-part");
    let partial = PathBuf::from(partial);
    let copy = || {
        fs::copy(from, &partial)?;
        let bytes = fs::metadata(&partial)?.len();
        fs::rename(&partial, to)?;
        Ok((bytes, sha256_file(to)?))
    };
    copy().inspect_err(|_| {
        let _ = fs::remove_file(&partial);
    })
}

fn copy_folder(from: &Path, to: &Path, name: &str, copied: &mut Copied) -> Result<(), String> {
    let words = |error: io::Error| error.to_string();
    if !fs::symlink_metadata(from).map_err(words)?.is_dir() {
        return Err(invalid("an item asset directory is unsafe"));
    }
    fs::create_dir_all(to).map_err(words)?;
    for entry in entries(from).map_err(words)? {
        let path = format!("{name}/{}", entry.file_name().to_string_lossy());
        let kind = entry.file_type().map_err(words)?;
        if kind.is_symlink() {
            let error = "symbolic links are not supported";
            copied.skipped.push(json!({ "path": path, "error": error }));
        } else if kind.is_dir() {
            copy_folder(&entry.path(), &to.join(entry.file_name()), &path, copied)?;
        } else if kind.is_file() {
            match copy_file(&entry.path(), &to.join(entry.file_name())) {
                Ok((bytes, sha256)) => {
                    copied
                        .files
                        .push(json!({ "path": path, "byteLength": bytes, "sha256": sha256 }));
                    copied.bytes += bytes;
                }
                Err(error) => copied
                    .skipped
                    .push(json!({ "path": path, "error": error.to_string() })),
            }
        }
    }
    Ok(())
}

fn copy_assets(items: &Path, to: &Path, ids: &[String]) -> Result<Copied, String> {
    let mut copied = Copied::default();
    for id in ids.iter().filter(|id| is_safe_item_id(id)) {
        let name = format!("assets/items/{id}");
        match fs::metadata(items.join(id)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
            Ok(found) if !found.is_dir() => {
                let error = "asset path is not a directory";
                copied.skipped.push(json!({ "path": name, "error": error }));
            }
            Ok(_) => copy_folder(&items.join(id), &to.join(id), &name, &mut copied)?,
        }
    }
    Ok(copied)
}

pub fn read_only(path: &Path) -> rusqlite::Result<Connection> {
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    connection.busy_timeout(Duration::from_secs(5))?;
    Ok(connection)
}

fn write(
    library: &Path,
    assets: &Path,
    folder: &Path,
    at: i64,
    app: &str,
) -> Result<Value, String> {
    let words = |error: io::Error| error.to_string();
    let database = folder.join("library.sqlite3");
    let to = database
        .to_str()
        .ok_or_else(|| invalid("choose a folder whose name is plain text"))?;
    read_only(library)
        .and_then(|library| library.execute("VACUUM INTO ?1", [to]))
        .map_err(failed)?;
    // What is counted and copied is what the snapshot holds, whatever is saved meanwhile.
    let snapshot = read_only(&database).map_err(failed)?;
    let ids = snapshot
        .prepare("SELECT id FROM items")
        .and_then(|mut ids| ids.query_map([], |row| row.get(0))?.collect())
        .map_err(failed)?;
    let ids: Vec<String> = ids;
    let count = |sql: &str| {
        snapshot
            .query_row(sql, [], |row| row.get::<_, i64>(0))
            .map_err(failed)
    };
    let archived = count("SELECT COUNT(*) FROM items WHERE archived = 1")?;
    let spaces = count("SELECT COUNT(*) FROM spaces")?;
    let schema = count("PRAGMA user_version")?;
    drop(snapshot);
    let database_bytes = fs::metadata(&database).map_err(words)?.len();
    let copied = copy_assets(
        &assets.join("items"),
        &folder.join("assets").join("items"),
        &ids,
    )?;
    let manifest = json!({
        "format": "inkling-export",
        "formatVersion": 1,
        "appVersion": app,
        "schemaVersion": schema,
        "exportedAt": at,
        "counts": {
            "items": ids.len(),
            "archivedItems": archived,
            "spaces": spaces,
            "assetFiles": copied.files.len(),
            "skippedAssets": copied.skipped.len(),
        },
        "bytes": { "database": database_bytes, "assets": copied.bytes },
        "assetFiles": copied.files,
        "skippedAssets": copied.skipped,
        "regenerable": {
            "tables": ["item_embeddings", "item_colors", "items_fts"],
            "columns": ["items.ocr_text", "items.content_fingerprint"],
        },
    });
    let written = serde_json::to_string_pretty(&manifest).map_err(|error| error.to_string())?;
    fs::write(folder.join("manifest.json"), written + "\n").map_err(words)?;
    Ok(json!({
        "directory": folder.to_string_lossy(),
        "items": ids.len(),
        "archivedItems": archived,
        "spaces": spaces,
        "assetFiles": copied.files.len(),
        "skippedAssets": copied.skipped.len(),
        "databaseBytes": database_bytes,
        "assetsBytes": copied.bytes,
    }))
}

/// A new folder for this export inside the chosen one, named by the user's own clock.
fn folder_in(chosen: &Path, assets: &Path, stamp: &str) -> Result<PathBuf, String> {
    let chosen = std::path::absolute(chosen).unwrap_or_default();
    if !chosen.is_dir() {
        return Err(invalid("choose an existing folder to export into"));
    }
    let real = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if real(&chosen).starts_with(real(assets)) {
        return Err(invalid("choose a folder outside inkling's own asset store"));
    }
    for index in 1..1000 {
        let again = if index == 1 {
            String::new()
        } else {
            format!("-{index}")
        };
        let folder = chosen.join(format!("inkling-export-{stamp}{again}"));
        match fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("all export directory names for this timestamp are already in use".into())
}

pub async fn export(library: &Library, input: &Value) -> Reply {
    let at = now();
    let behind = input["timezoneOffsetMinutes"].as_f64().unwrap_or(0.0);
    let stamp: String = library
        .connection
        .query_row(
            "SELECT strftime('%Y-%m-%d-%H%M%S', ?1, 'unixepoch')",
            [at / 1000 - (behind * 60.0) as i64],
            |row| row.get(0),
        )
        .map_err(failed)?;
    let chosen = PathBuf::from(text(input, "destination").unwrap_or_default());
    let (database, assets) = (library.database_path.clone(), library.assets());
    let app = library.programs.app_version.clone();
    let report = tokio::task::spawn_blocking(move || {
        let mut folder = Folder::new(folder_in(&chosen, &assets, &stamp)?);
        let report = write(&database, &assets, &folder.path, at, &app)?;
        folder.is_kept = true;
        Ok::<_, String>(report)
    })
    .await
    .map_err(|error| error.to_string())??;
    library
        .connection
        .execute(
            "INSERT INTO app_settings (key, value) VALUES ('last_export', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [json!({ "exportedAt": at, "items": report["items"] }).to_string()],
        )
        .map_err(failed)?;
    Ok(report)
}

/// A setting that holds JSON, or `Null` when it is missing or damaged.
pub fn setting(library: &Library, key: &str) -> Reply {
    let value: Option<String> = library
        .connection
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            [key],
            |row| row.get(0),
        )
        .optional()
        .map_err(failed)?;
    Ok(value
        .and_then(|value| read_json(value.as_bytes()).ok())
        .unwrap_or(Value::Null))
}

pub fn last(library: &Library) -> Reply {
    let last = setting(library, "last_export")?;
    let is_whole = last["exportedAt"].is_number() && last["items"].is_i64();
    Ok(if is_whole {
        json!({ "exportedAt": last["exportedAt"], "items": last["items"] })
    } else {
        Value::Null
    })
}

fn folder_bytes(folder: &Path) -> io::Result<u64> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        entries => entries?,
    };
    let mut bytes = 0;
    for entry in entries {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            bytes += folder_bytes(&entry.path())?;
        } else if kind.is_file() {
            bytes += entry.metadata()?.len();
        }
    }
    Ok(bytes)
}

/// What the library takes on disk, counted once and again when asked to.
pub async fn library_size(library: &Library, input: &Value) -> Reply {
    if let (Some(bytes), false) = (library.size.get(), input["refresh"] == true) {
        return Ok(json!(bytes));
    }
    let (database, assets) = (library.database_path.clone(), library.assets());
    let bytes = tokio::task::spawn_blocking(move || {
        Ok::<_, io::Error>(fs::metadata(database)?.len() + folder_bytes(&assets)?)
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| error.to_string())?;
    library.size.set(Some(bytes));
    Ok(json!(bytes))
}
