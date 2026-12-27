//! Strongly typed JSON-RPC 2.0 dispatcher for library and agent RPC calls.

use crate::state::AppState;
use inkling_core::new_id;
use inkling_media::{DEFAULT_THUMBNAIL_MAX_EDGE, generate_thumbnail};
use inkling_protocol::rpc::{
    ByIdParams, CaptureUrlInput, CardsParams, CreateNoteInput, CreateQuoteInput, CreateSpaceInput,
    IdsParams, ItemIdParams, ItemIdsParams, JobIdParams, SaveFileInput, SearchParams,
    SetArchivedManyParams, SetArchivedParams, ShuffleParams, SimilarParams, SpaceItemParams,
    SpaceItemsParams, SwapSpacesParams, UpdateItemInput, UpdateSpaceInput, error_codes,
};
use inkling_protocol::{
    LibraryChange, LibraryError, LibraryMethod, RpcError, RpcRequest, RpcResponse,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::fs;

/// Client privilege tier controlling whether desktop-only RPCs are permitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientScope {
    Desktop,
    Web,
}

/// Dispatches a JSON-RPC 2.0 request to the typed `LibraryMethod` handler.
pub async fn dispatch_library(
    state: &AppState,
    scope: ClientScope,
    request: RpcRequest,
) -> RpcResponse {
    let id = request.id;
    let method = match LibraryMethod::decode(&request.method, &request.params) {
        Ok(m) => m,
        Err(err) => return RpcResponse::err(id, err),
    };

    if scope == ClientScope::Web && method.is_desktop_only() {
        return RpcResponse::err(
            id,
            RpcError::new(
                error_codes::FORBIDDEN_WEB_METHOD,
                format!(
                    "method `{}` is restricted to desktop clients",
                    request.method
                ),
                None,
            ),
        );
    }

    match execute_library(state, method).await {
        Ok(result) => RpcResponse::ok(id, result),
        Err(err) => RpcResponse::err(id, RpcError::from_library(&err)),
    }
}

fn to_value<T: Serialize>(value: &T) -> Result<Value, LibraryError> {
    serde_json::to_value(value).map_err(|e| LibraryError::new(e.to_string()))
}

#[allow(clippy::too_many_lines)]
async fn execute_library(state: &AppState, method: LibraryMethod) -> Result<Value, LibraryError> {
    match method {
        LibraryMethod::Status => to_value(&state.db.status().await?),
        LibraryMethod::KindCounts => to_value(&state.db.kind_counts().await?),
        LibraryMethod::Cards(CardsParams {
            scope,
            cursor,
            limit,
        }) => to_value(
            &state
                .db
                .list_cards(&scope, cursor.as_deref(), limit)
                .await?,
        ),
        LibraryMethod::CardsById(IdsParams { ids }) => to_value(&state.db.cards_by_id(&ids).await?),
        LibraryMethod::Item(ByIdParams { id }) => to_value(&state.db.get_item(&id).await?),
        LibraryMethod::ItemContent(ByIdParams { id }) => {
            to_value(&state.db.get_item_content(&id).await?)
        }
        LibraryMethod::ArticleHtml(ByIdParams { id }) => {
            to_value(&state.db.get_article_html(&id).await?)
        }
        LibraryMethod::Search(SearchParams {
            query,
            limit,
            instant,
            ..
        }) => to_value(
            &state
                .db
                .search_text(&query, limit, instant.unwrap_or(false))
                .await?,
        ),
        LibraryMethod::Similar(SimilarParams { id, by, limit }) => {
            to_value(&state.db.similar_items(&id, by, limit).await?)
        }
        LibraryMethod::Shuffle(ShuffleParams { space_id, limit }) => {
            to_value(&state.db.shuffle(space_id.as_deref(), limit).await?)
        }
        LibraryMethod::CreateNote(input) => handle_create_note(state, input).await,
        LibraryMethod::CreateQuote(input) => handle_create_quote(state, input).await,
        LibraryMethod::CaptureUrl(input) => handle_capture_url(state, input).await,
        LibraryMethod::SaveFile(input) => handle_save_file(state, input).await,
        LibraryMethod::SaveScreenshot(input) => {
            let _ = handle_save_file(state, input).await?;
            Ok(Value::Bool(true))
        }
        LibraryMethod::UpdateItem(input) => handle_update_item(state, *input).await,
        LibraryMethod::SetArchived(SetArchivedParams { id, archived }) => {
            let card = state.db.set_archived(&id, archived).await?;
            state.emit(LibraryChange::ItemsChanged { ids: vec![id] });
            to_value(&card)
        }
        LibraryMethod::SetArchivedMany(SetArchivedManyParams { ids, archived }) => {
            let moved = state.db.set_archived_many(&ids, archived).await?;
            let changed_ids: Vec<String> = moved.iter().map(|c| c.id.clone()).collect();
            if !changed_ids.is_empty() {
                state.emit(LibraryChange::ItemsChanged { ids: changed_ids });
            }
            to_value(&moved)
        }
        LibraryMethod::DeleteItem(ByIdParams { id }) => {
            state.db.delete_item(&id).await?;
            state.emit(LibraryChange::ItemsRemoved { ids: vec![id] });
            Ok(Value::Null)
        }
        LibraryMethod::DeleteArchived => {
            let removed = state.db.delete_archived().await?;
            if !removed.is_empty() {
                state.emit(LibraryChange::ItemsRemoved {
                    ids: removed.clone(),
                });
            }
            to_value(&removed)
        }
        LibraryMethod::SampleCount => to_value(&state.db.sample_count().await?),
        LibraryMethod::RemoveSamples => {
            let removed = state.db.remove_samples().await?;
            if !removed.is_empty() {
                state.emit(LibraryChange::ItemsRemoved {
                    ids: removed.clone(),
                });
            }
            to_value(&removed)
        }
        LibraryMethod::Spaces => to_value(&state.db.list_spaces().await?),
        LibraryMethod::CreateSpace(input) => handle_create_space(state, input).await,
        LibraryMethod::UpdateSpace(input) => handle_update_space(state, input).await,
        LibraryMethod::DeleteSpace(ByIdParams { id }) => {
            if let Some(snap) = state.db.delete_space(&id).await? {
                if let Ok(mut guard) = state.deleted_spaces.lock() {
                    guard.insert(id, snap);
                }
                state.emit(LibraryChange::SpacesChanged {});
            }
            Ok(Value::Null)
        }
        LibraryMethod::RestoreSpace(ByIdParams { id }) => {
            let snap = state
                .deleted_spaces
                .lock()
                .ok()
                .and_then(|mut g| g.remove(&id))
                .ok_or_else(|| {
                    LibraryError::new("deleted space snapshot is no longer available")
                })?;
            let spaces = state.db.restore_space(snap).await?;
            state.emit(LibraryChange::SpacesChanged {});
            to_value(&spaces)
        }
        LibraryMethod::SwapSpaces(SwapSpacesParams {
            first_id,
            second_id,
        }) => {
            let spaces = state.db.swap_spaces(&first_id, &second_id).await?;
            state.emit(LibraryChange::SpacesChanged {});
            to_value(&spaces)
        }
        LibraryMethod::AddToSpace(SpaceItemParams { space_id, item_id }) => {
            if state.db.add_to_space(&space_id, &item_id).await? {
                state.emit(LibraryChange::SpacesChanged {});
            }
            Ok(Value::Null)
        }
        LibraryMethod::RemoveFromSpace(SpaceItemParams { space_id, item_id }) => {
            if state.db.remove_from_space(&space_id, &item_id).await? {
                state.emit(LibraryChange::SpacesChanged {});
            }
            Ok(Value::Null)
        }
        LibraryMethod::AddManyToSpace(SpaceItemsParams { space_id, item_ids }) => {
            let changed = state.db.add_many_to_space(&space_id, &item_ids).await?;
            if !changed.is_empty() {
                state.emit(LibraryChange::SpacesChanged {});
            }
            to_value(&changed)
        }
        LibraryMethod::RemoveManyFromSpace(SpaceItemsParams { space_id, item_ids }) => {
            let changed = state
                .db
                .remove_many_from_space(&space_id, &item_ids)
                .await?;
            if !changed.is_empty() {
                state.emit(LibraryChange::SpacesChanged {});
            }
            to_value(&changed)
        }
        LibraryMethod::ItemSpaces(ItemIdParams { item_id }) => {
            to_value(&state.db.item_spaces(&item_id).await?)
        }
        LibraryMethod::ItemSpaceExclusions(ItemIdParams { item_id }) => {
            to_value(&state.db.item_space_exclusions(&item_id).await?)
        }
        LibraryMethod::JobsFor(ItemIdsParams { item_ids }) => {
            to_value(&state.db.jobs_for(&item_ids).await?)
        }
        LibraryMethod::ActiveJobs => to_value(&state.db.active_jobs().await?),
        LibraryMethod::WaitForIdleJobs
        | LibraryMethod::LastExport
        | LibraryMethod::LastLinkImport => Ok(Value::Null),
        LibraryMethod::RetryJob(JobIdParams { job_id }) => {
            to_value(&state.db.retry_job(&job_id).await?)
        }
        LibraryMethod::RunOcr(ItemIdParams { item_id }) => {
            let _ = state.db.enqueue_job(&item_id, "ocr", 3).await?;
            state.emit(LibraryChange::JobsChanged {
                item_ids: vec![item_id],
            });
            Ok(Value::String(String::new()))
        }
        LibraryMethod::OnboardingCompleted => to_value(&state.db.onboarding_completed().await?),
        LibraryMethod::CompleteOnboarding => {
            state.db.complete_onboarding().await?;
            Ok(Value::Null)
        }
        LibraryMethod::AgentAccess => {
            let current = state.agent_access.lock().map_or_default(|g| *g);
            to_value(&current)
        }
        LibraryMethod::SetAgentAccess(next) => {
            if let Ok(mut guard) = state.agent_access.lock() {
                *guard = next;
            }
            to_value(&next)
        }
        LibraryMethod::WebAccess => to_value(&state.current_web_access()),
        LibraryMethod::SetWebAccess(params) => {
            let mut access = state.current_web_access();
            access.enabled = params.enabled;
            if let Ok(mut guard) = state.web_access.lock() {
                guard.clone_from(&access);
            }
            to_value(&access)
        }
        LibraryMethod::ResetWebAccess => {
            let _ = state.rotate_pairing_token();
            to_value(&state.current_web_access())
        }
        LibraryMethod::LibrarySize(_) => Ok(json!(0)),
        LibraryMethod::ExportLibrary(_)
        | LibraryMethod::ImportLibrary(_)
        | LibraryMethod::ImportLinks(_)
        | LibraryMethod::UndoLinkImport(_) => Err(LibraryError::new(
            "sync operations require inkling-sync wiring",
        )),
    }
}

async fn handle_create_note(
    state: &AppState,
    input: CreateNoteInput,
) -> Result<Value, LibraryError> {
    let created = state.db.create_note(input).await?;
    state.emit(LibraryChange::ItemsChanged {
        ids: vec![created.detail.id.clone()],
    });
    to_value(&created)
}

async fn handle_create_quote(
    state: &AppState,
    input: CreateQuoteInput,
) -> Result<Value, LibraryError> {
    let created = state.db.create_quote(input).await?;
    state.emit(LibraryChange::ItemsChanged {
        ids: vec![created.detail.id.clone()],
    });
    to_value(&created)
}

async fn handle_capture_url(
    state: &AppState,
    input: CaptureUrlInput,
) -> Result<Value, LibraryError> {
    let created = state.db.capture_url(input).await?;
    if !created.existing {
        let _ = state
            .db
            .enqueue_job(&created.detail.id, "extract-url", 3)
            .await?;
        state.emit(LibraryChange::ItemsChanged {
            ids: vec![created.detail.id.clone()],
        });
    }
    to_value(&created)
}

async fn handle_save_file(state: &AppState, input: SaveFileInput) -> Result<Value, LibraryError> {
    let item_id = new_id();
    let safe_name = sanitize_file_name(&input.file_name);
    let target = state
        .paths
        .plan_item_asset(&item_id, &safe_name)
        .map_err(|e| LibraryError::new(e.to_string()))?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| LibraryError::new(e.to_string()))?;
    }
    fs::write(&target, &input.bytes).map_err(|e| LibraryError::new(e.to_string()))?;

    let mut thumb_rel = None;
    if let Ok(thumb) = generate_thumbnail(&input.bytes, DEFAULT_THUMBNAIL_MAX_EDGE) {
        let thumb_path = state
            .paths
            .plan_item_asset(&item_id, "thumb.png")
            .map_err(|e| LibraryError::new(e.to_string()))?;
        fs::write(&thumb_path, &thumb.bytes).map_err(|e| LibraryError::new(e.to_string()))?;
        thumb_rel = Some(format!("assets/items/{item_id}/thumb.png"));
    }

    let created = state
        .db
        .create_note(CreateNoteInput {
            title: Some(safe_name.clone()),
            body: String::new(),
            metadata: None,
            sample: input.sample,
        })
        .await?;
    let _ = state
        .db
        .update_item(UpdateItemInput {
            id: created.detail.id.clone(),
            title: None,
            description: None,
            body: None,
            body_format: None,
            note: None,
            source_url: None,
            source_label: None,
            local_asset_path: Some(format!("assets/items/{item_id}/{safe_name}")),
            thumbnail_path: thumb_rel,
            metadata: None,
            metadata_patch: None,
        })
        .await?;

    state.emit(LibraryChange::ItemsChanged {
        ids: vec![created.detail.id.clone()],
    });
    to_value(&created)
}

async fn handle_update_item(
    state: &AppState,
    input: UpdateItemInput,
) -> Result<Value, LibraryError> {
    let id = input.id.clone();
    let card = state.db.update_item(input).await?;
    state.emit(LibraryChange::ItemsChanged { ids: vec![id] });
    to_value(&card)
}

async fn handle_create_space(
    state: &AppState,
    input: CreateSpaceInput,
) -> Result<Value, LibraryError> {
    let space = state.db.create_space(input).await?;
    state.emit(LibraryChange::SpacesChanged {});
    to_value(&space)
}

async fn handle_update_space(
    state: &AppState,
    input: UpdateSpaceInput,
) -> Result<Value, LibraryError> {
    let space = state.db.update_space(input).await?;
    state.emit(LibraryChange::SpacesChanged {});
    to_value(&space)
}

fn sanitize_file_name(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .take(120)
        .collect();
    if clean.is_empty() || clean == "." || clean == ".." {
        "file.bin".to_owned()
    } else {
        clean
    }
}
