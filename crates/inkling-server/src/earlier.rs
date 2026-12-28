//! Brings the library an earlier inkling kept into the one being served.

use crate::state::AppState;
use inkling_protocol::LibraryChange;
use std::path::PathBuf;
use tokio::task::JoinHandle;

/// Starts the copy in the background and reports cards as they arrive. It stops when
/// the server does and carries on next launch. `folders` without an earlier library,
/// or with one already brought over, are passed by.
pub async fn bring_over_earlier_libraries(
    state: &AppState,
    folders: Vec<PathBuf>,
) -> JoinHandle<()> {
    let mut waiting = Vec::new();
    for folder in folders {
        match inkling_sync::has_earlier_library(&state.db, &folder).await {
            Ok(true) => waiting.push(folder),
            Ok(false) => {}
            Err(error) => tracing::error!(%error, "could not look for an earlier library"),
        }
    }
    // Someone with a library has seen inkling before.
    if !waiting.is_empty()
        && let Err(error) = state.db.complete_onboarding().await
    {
        tracing::warn!(%error, "could not skip the welcome");
    }
    let state = state.clone();
    tokio::spawn(async move {
        for folder in waiting {
            let outcome =
                inkling_sync::adopt_earlier_library(&state.db, &state.paths, &folder, |_| {
                    state.emit(LibraryChange::LibraryReplaced {});
                    !state.shutdown.is_cancelled()
                })
                .await;
            match outcome {
                Ok(Some(report)) => tracing::info!(
                    items = report.imported_items,
                    spaces = report.imported_spaces,
                    files = report.asset_files,
                    "brought over the earlier library"
                ),
                Ok(None) => {}
                Err(error) => tracing::error!(
                    %error,
                    "the earlier library was not brought over; it is untouched and will be tried again"
                ),
            }
        }
    })
}
