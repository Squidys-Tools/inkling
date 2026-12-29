//! Screenshot auto-import: saves the new pictures that land in the watched folders.

use std::path::{Path, PathBuf};
use std::time::Duration;

use inkling_jobs::files::{NewFile, save_file};
use inkling_screenshots::import::{FolderImport, NewShot};
use inkling_server::state::AppState;

const LOOK_EVERY: Duration = Duration::from_millis(if cfg!(test) { 50 } else { 2000 });

fn checkpoint(state: &AppState) -> PathBuf {
    state.paths.root().join("auto-import.json")
}

/// Where the system keeps screenshots unless told otherwise.
fn default_folder() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(Path::new(&home).join("Pictures").join("Screenshots"))
}

/// Turns auto-import on or off. Turning it off forgets what was seen, so turning it on again
/// skips what is in the folders by then.
pub(crate) fn set_import(state: &AppState, enabled: bool) {
    let Ok(mut config) = state.screenshots.lock() else {
        return;
    };
    config.enabled = enabled;
    if enabled && config.directories.is_empty() {
        config.directories.extend(default_folder());
    }
    if !enabled {
        let _ = std::fs::remove_file(checkpoint(state));
    }
}

async fn save(state: &AppState, shot: &NewShot) -> bool {
    let saved = save_file(
        &state.db,
        &state.paths,
        NewFile {
            name: &shot.name,
            mime_type: None,
            kind: Some("image"),
            bytes: &shot.bytes,
            source_label: Some("Screenshots"),
            sample: false,
        },
    )
    .await;
    match saved {
        Ok(saved) => {
            state.emit_item_changed(&saved.detail.id);
            true
        }
        Err(error) => {
            tracing::warn!(%error, "could not import a screenshot; it will be tried again");
            false
        }
    }
}

pub(crate) async fn follow_folders(state: AppState) {
    let mut watching: Option<FolderImport> = None;
    let mut tick = tokio::time::interval(LOOK_EVERY);
    loop {
        tick.tick().await;
        let config = state
            .screenshots
            .lock()
            .map_or_default(|config| config.clone());
        if !config.enabled {
            // A program may have turned it off without going through `set_import`.
            if watching.take().is_some() {
                let _ = std::fs::remove_file(checkpoint(&state));
            }
            continue;
        }
        let mut import = watching
            .take()
            .unwrap_or_else(|| FolderImport::open(checkpoint(&state)));
        // Looking reads whole pictures, so it runs off the async workers.
        let looked = tokio::task::spawn_blocking(move || {
            if let Err(error) = import.watch(&config.directories) {
                tracing::warn!(%error, "could not record what the screenshot folders hold");
            }
            let shots = import.poll();
            (import, shots)
        })
        .await;
        let Ok((mut import, shots)) = looked else {
            continue;
        };
        for shot in shots {
            if save(&state, &shot).await
                && let Err(error) = import.done(&shot)
            {
                tracing::warn!(%error, "could not record an imported screenshot");
            }
        }
        watching = Some(import);
    }
}
