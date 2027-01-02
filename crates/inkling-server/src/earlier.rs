//! Brings what an earlier inkling kept, its library and its Trails, up to date.

use crate::state::AppState;
use inkling_protocol::LibraryChange;
use std::path::PathBuf;
use tokio::task::JoinHandle;

/// Starts copying earlier libraries in the background and emits change notifications.
///
/// Stops gracefully when the server shuts down and resumes on the next launch. Folders
/// without an earlier library, or already imported, are skipped. Trails become Piles last,
/// once everything they can find is in.
pub async fn bring_over_earlier_libraries(
    state: &AppState,
    folders: Vec<PathBuf>,
) -> JoinHandle<()> {
    // Before the cards are read for the first time.
    if let Err(error) = inkling_sync::repair_earlier_link_kinds(&state.db).await {
        tracing::warn!(%error, "could not repair the cards of links brought over earlier");
    }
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
        // A run cut short has not brought everything a Trail should find.
        if !state.shutdown.is_cancelled() {
            trails_to_piles(&state).await;
        }
    })
}

/// Turns the Trails an older library or backup held into Piles of what they find. One that
/// could not be turned stays as it is and is tried again on the next launch.
pub async fn trails_to_piles(state: &AppState) {
    match inkling_search::convert_trails(&state.db, Some(&state.embedder)).await {
        Ok(0) => {}
        Ok(trails) => {
            tracing::info!(trails, "turned Trails into Piles");
            state.emit(LibraryChange::SpacesChanged {});
        }
        Err(error) => tracing::error!(%error, "could not turn every Trail into a Pile"),
    }
}
