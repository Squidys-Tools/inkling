//! What an `inkling://` link does, whether the system hands it to the app or a program sends it.

use crate::state::AppState;
use inkling_db::DbError;
use inkling_deeplink::{DeepLinkError, DeepLinkIntent, parse_deeplink};
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput, CreateQuoteInput};
use inkling_protocol::{cut_attribution, cut_quote, cut_title};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DeepLinkFailure {
    #[error(transparent)]
    Link(#[from] DeepLinkError),
    #[error(transparent)]
    Save(#[from] DbError),
}

/// What a link did, or what it asks the window to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenedLink {
    pub action: &'static str,
    /// The item saved or named, the Space named, or the words to search for.
    pub target: Option<String>,
    /// The library already held what the link carries.
    pub existing: bool,
}

/// Saves what a link carries.
///
/// # Errors
/// Returns [`DeepLinkFailure`] for a link inkling does not accept, or a save that failed.
pub async fn open_deep_link(state: &AppState, url: &str) -> Result<OpenedLink, DeepLinkFailure> {
    let (action, target, existing) = match parse_deeplink(url)? {
        DeepLinkIntent::SaveUrl { url, title } => {
            let saved = state
                .db
                .capture_url(CaptureUrlInput {
                    source_url: url,
                    capture_source: Some("deeplink".to_owned()),
                    title: title.map(|t| cut_title(&t)),
                })
                .await?;
            state.emit_item_changed(&saved.detail.id);
            ("save-url", Some(saved.detail.id), saved.existing)
        }
        DeepLinkIntent::SaveNote { title, body } => {
            let saved = state
                .db
                .create_note(CreateNoteInput {
                    title,
                    body,
                    metadata: None,
                    sample: Some(false),
                })
                .await?;
            state.emit_item_changed(&saved.detail.id);
            ("save-note", Some(saved.detail.id), saved.existing)
        }
        DeepLinkIntent::SaveQuote {
            body,
            attribution,
            source_url,
        } => {
            let saved = state
                .db
                .create_quote(CreateQuoteInput {
                    body: cut_quote(&body),
                    attribution: attribution.map(|a| cut_attribution(&a)),
                    source_url,
                    metadata: None,
                    sample: Some(false),
                })
                .await?;
            state.emit_item_changed(&saved.detail.id);
            ("save-quote", Some(saved.detail.id), saved.existing)
        }
        DeepLinkIntent::OpenItem { item_id } => ("open-item", Some(item_id), false),
        DeepLinkIntent::OpenSpace { space_id } => ("open-space", Some(space_id), false),
        DeepLinkIntent::FocusSearch { query } => ("focus-search", query, false),
    };
    Ok(OpenedLink {
        action,
        target,
        existing,
    })
}
