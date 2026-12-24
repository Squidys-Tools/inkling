//! Effect RPC's worker protocol, as `packages/rpc-electron/src/server.ts` serves it:
//! `[0]` when ready, `[0, message]` or `[1]` (gone) from the client, `[1, response]` back.

use crate::cards::{self, Reply};
use crate::database::Library;
use crate::wire::{read_frame, write_frame, MAX_FRAME_BYTES};
use crate::{export, files, import, jobs, kinds, links, queue, search, spaces, writes};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::HashMap;
use std::io;
use std::rc::Rc;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc::unbounded_channel;
use tokio::task::{AbortHandle, JoinSet};

/// Why a call failed: words for the user, and a code where a program needs to know.
#[derive(Debug)]
pub struct Failure {
    pub message: Cow<'static, str>,
    pub code: Option<&'static str>,
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Failure {
            message: message.into(),
            code: None,
        }
    }
}

fn answer(library: &Library, tag: &str, payload: &Value) -> Reply {
    match tag {
        "status" => cards::status(library),
        "cardsById" => cards::by_id(library, payload),
        "item" => cards::item(library, payload),
        "itemContent" => cards::content(library, payload),
        "articleHtml" => cards::article_html(library, payload),
        "spaces" => cards::spaces(library),
        "sampleCount" => cards::sample_count(library),
        "onboardingCompleted" => cards::onboarding_completed(library),
        "createNote" => writes::create_note(library, payload),
        "createQuote" => writes::create_quote(library, payload),
        "captureUrl" => writes::capture_url(library, payload),
        "updateItem" => writes::update_item(library, payload),
        "setArchived" => writes::set_archived(library, payload),
        "setArchivedMany" => writes::set_archived_many(library, payload),
        "deleteItem" => writes::delete_item(library, payload),
        "deleteArchived" => writes::delete_archived(library),
        "removeSamples" => writes::remove_samples(library),
        "completeOnboarding" => writes::complete_onboarding(library),
        "kindCounts" => kinds::counts(library),
        "similar" => search::similar(library, payload),
        "createSpace" => spaces::create(library, payload),
        "updateSpace" => spaces::update(library, payload),
        "deleteSpace" => spaces::delete(library, payload),
        "restoreSpace" => spaces::restore(library, payload),
        "swapSpaces" => spaces::swap(library, payload),
        "addToSpace" => spaces::add_item(library, payload),
        "removeFromSpace" => spaces::remove_item(library, payload),
        "addManyToSpace" => spaces::add_items(library, payload),
        "removeManyFromSpace" => spaces::remove_items(library, payload),
        "itemSpaces" => spaces::of_item(library, payload),
        "itemSpaceExclusions" => spaces::excluding_item(library, payload),
        "jobsFor" => jobs::of_items(library, payload),
        "activeJobs" => jobs::active(library),
        "retryJob" => jobs::retry(library, payload),
        "runOcr" => jobs::run_ocr(library, payload),
        "lastExport" => export::last(library),
        "lastLinkImport" => links::last(library),
        "undoLinkImport" => links::undo(library, payload),
        _ => Err(format!("{tag} is not available in this service yet")),
    }
}

/// Calls that wait, for the worker, the queue or the disk, while others are answered.
const WAITING: [&str; 10] = [
    "cards",
    "exportLibrary",
    "importLibrary",
    "importLinks",
    "librarySize",
    "saveFile",
    "saveScreenshot",
    "search",
    "shuffle",
    "waitForIdleJobs",
];

async fn answer_later(
    library: &Rc<Library>,
    tag: &str,
    payload: &mut Value,
) -> Result<Value, Failure> {
    let reply = match tag {
        "saveFile" => return files::save(library, payload).await,
        "saveScreenshot" => return files::save_screenshot(library, payload).await,
        "cards" => {
            let meaning = spaces::meaning(library, payload["scope"]["spaceId"].as_str()).await?;
            cards::page(library, payload, &meaning)
        }
        "exportLibrary" => export::export(library, payload).await,
        "importLibrary" => import::import(library, payload).await,
        "importLinks" => links::import(library, payload).await,
        "librarySize" => export::library_size(library, payload).await,
        "search" => search::search(library, payload).await,
        "shuffle" => {
            let meaning = spaces::meaning(library, payload["spaceId"].as_str()).await?;
            spaces::shuffle(library, payload, &meaning)
        }
        _ => queue::idle(library).await.map(|()| Value::Null),
    };
    Ok(reply?)
}

fn tag(message: &Value) -> &str {
    message["tag"].as_str().unwrap_or_default()
}

fn exit(request: &Value, reply: Result<Value, Failure>) -> Value {
    let exit = match reply {
        Ok(value) => json!({ "_tag": "Success", "value": value }),
        Err(Failure { message, code }) => {
            let mut error = json!({ "_tag": "LibraryError", "message": message });
            if let Some(code) = code {
                error["code"] = json!(code);
            }
            json!({ "_tag": "Failure", "cause": [{ "_tag": "Fail", "error": error }] })
        }
    };
    json!({ "_tag": "Exit", "requestId": request, "exit": exit })
}

pub async fn serve<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    library: Rc<Library>,
) -> io::Result<()> {
    let (mut input, mut output) = tokio::io::split(stream);
    // Answers and changes share the way out, so a change made by a call arrives before its
    // answer, and reading never waits for a slow reader.
    let (sender, mut outgoing) = unbounded_channel::<Value>();
    let write = async {
        write_frame(&mut output, &json!([0])).await?;
        while let Some(response) = outgoing.recv().await {
            write_frame(&mut output, &json!([1, response])).await?;
        }
        Ok(())
    };
    // Calls that wait for something. They end with the connection.
    let mut calls = JoinSet::new();
    let mut running = HashMap::new();
    let read = async {
        loop {
            let mut envelope = read_frame(&mut input, MAX_FRAME_BYTES).await?;
            if envelope[0] == 1 {
                return Ok(());
            }
            let message = &mut envelope[1];
            let response = match message["_tag"].as_str() {
                Some("Ping") => json!({ "_tag": "Pong" }),
                Some("Request") if message["tag"] == "changes" => {
                    library.subscribe(&sender, message["id"].clone());
                    continue;
                }
                Some("Request") if WAITING.contains(&tag(message)) => {
                    let (library, sender) = (library.clone(), sender.clone());
                    let mut message = message.take();
                    let id = message["id"].to_string();
                    let call = calls.spawn_local(async move {
                        let mut payload = message["payload"].take();
                        let reply = answer_later(&library, tag(&message), &mut payload).await;
                        let _ = sender.send(exit(&message["id"], reply));
                    });
                    while calls.try_join_next().is_some() {}
                    running.retain(|_, call: &mut AbortHandle| !call.is_finished());
                    running.insert(id, call);
                    continue;
                }
                Some("Request") => {
                    let reply = answer(&library, tag(message), &message["payload"]);
                    exit(&message["id"], reply.map_err(Failure::from))
                }
                Some("Interrupt") => {
                    if let Some(call) = running.remove(&message["requestId"].to_string()) {
                        call.abort();
                    }
                    library.unsubscribe(&sender, &message["requestId"]);
                    continue;
                }
                // Acknowledgements of changes sent.
                _ => continue,
            };
            // It fails only once the other half has ended, and that ends this one too.
            let _ = sender.send(response);
        }
    };
    let ended = tokio::select! {
        ended = read => ended,
        ended = write => ended,
    };
    library.unsubscribe_all(&sender);
    ended
}
