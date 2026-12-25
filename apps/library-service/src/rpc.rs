//! Effect RPC's worker protocol, as `packages/rpc-electron/src/server.ts` serves it:
//! `[0]` when ready, `[0, message]` or `[1]` (gone) from the client, `[1, response]` back.

use crate::cards::{self, Reply};
use crate::database::Library;
use crate::wire::{read_frame, write_frame, MAX_FRAME_BYTES};
use crate::{agent, export, files, import, jobs, kinds, links, queue, search, spaces, web, writes};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::HashMap;
use std::io;
use std::rc::Rc;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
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
        "agentAccess" => Ok(library.agents.current()),
        "setAgentAccess" => library.agents.set(payload),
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
const WAITING: [&str; 13] = [
    "cards",
    "exportLibrary",
    "importLibrary",
    "importLinks",
    "librarySize",
    "resetWebAccess",
    "saveFile",
    "saveScreenshot",
    "search",
    "setWebAccess",
    "shuffle",
    "waitForIdleJobs",
    "webAccess",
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
        "resetWebAccess" => web::reset(library).await,
        "search" => search::search(library, payload).await,
        "setWebAccess" => web::set_enabled(library, payload["enabled"] == true).await,
        "shuffle" => {
            let meaning = spaces::meaning(library, payload["spaceId"].as_str()).await?;
            spaces::shuffle(library, payload, &meaning)
        }
        "webAccess" => Ok(web::status(library).await),
        _ => queue::idle(library).await.map(|()| Value::Null),
    };
    Ok(reply?)
}

fn tag(message: &Value) -> &str {
    message["tag"].as_str().unwrap_or_default()
}

fn exited(request: &Value, exit: Value) -> Value {
    json!({ "_tag": "Exit", "requestId": request, "exit": exit })
}

fn exit(reply: Result<Value, Failure>) -> Value {
    match reply {
        Ok(value) => json!({ "_tag": "Success", "value": value }),
        Err(Failure { message, code }) => {
            let mut error = json!({ "_tag": "LibraryError", "message": message });
            if let Some(code) = code {
                error["code"] = json!(code);
            }
            json!({ "_tag": "Failure", "cause": [{ "_tag": "Fail", "error": error }] })
        }
    }
}

/// Calls that name a path on this computer or change who may reach it, which a browser does not
/// get: `desktopOnlyRpcs` in `packages/contracts/src/library.ts`.
const DESKTOP_ONLY: [&str; 9] = [
    "saveScreenshot",
    "waitForIdleJobs",
    "exportLibrary",
    "importLibrary",
    "webAccess",
    "setWebAccess",
    "resetWebAccess",
    "agentAccess",
    "setAgentAccess",
];

#[derive(Clone, Copy, PartialEq)]
pub enum Caller {
    App,
    Browser,
    /// An AI tool or the `inkling` command, which gets `AgentRpcs` and nothing of the app's.
    Agent,
}

impl Caller {
    fn may_call(self, tag: &str) -> bool {
        match self {
            Caller::App => true,
            Caller::Browser => !DESKTOP_ONLY.contains(&tag),
            Caller::Agent => agent::CALLS.contains(&tag),
        }
    }
}

/// One client's calls. Dropped, it ends them and the client's `changes`.
pub struct Session {
    library: Rc<Library>,
    /// Answers and changes share the way out, so a change made by a call arrives before its
    /// answer, and reading never waits for a slow reader.
    sender: UnboundedSender<Value>,
    /// Calls that wait for something.
    calls: JoinSet<()>,
    running: HashMap<String, AbortHandle>,
    caller: Caller,
}

impl Session {
    pub fn new(library: Rc<Library>, sender: UnboundedSender<Value>, caller: Caller) -> Self {
        Session {
            library,
            sender,
            calls: JoinSet::new(),
            running: HashMap::new(),
            caller,
        }
    }

    pub fn receive(&mut self, mut message: Value) {
        let response = match message["_tag"].as_str() {
            Some("Ping") => json!({ "_tag": "Pong" }),
            Some("Request") if !self.caller.may_call(tag(&message)) => {
                let defect = format!("Unknown request tag: {}", tag(&message));
                let cause = json!([{ "_tag": "Die", "defect": defect }]);
                exited(&message["id"], json!({ "_tag": "Failure", "cause": cause }))
            }
            Some("Request") if message["tag"] == "changes" => {
                self.library.subscribe(&self.sender, message["id"].clone());
                return;
            }
            Some("Request") if self.caller == Caller::Agent || WAITING.contains(&tag(&message)) => {
                let (library, sender) = (self.library.clone(), self.sender.clone());
                let id = message["id"].to_string();
                let is_agent = self.caller == Caller::Agent;
                let call = self.calls.spawn_local(async move {
                    let mut payload = message["payload"].take();
                    let exit = if is_agent {
                        agent::answer(&library, tag(&message), &mut payload).await
                    } else {
                        exit(answer_later(&library, tag(&message), &mut payload).await)
                    };
                    let _ = sender.send(exited(&message["id"], exit));
                });
                while self.calls.try_join_next().is_some() {}
                self.running.retain(|_, call| !call.is_finished());
                self.running.insert(id, call);
                return;
            }
            Some("Request") => {
                let reply = answer(&self.library, tag(&message), &message["payload"]);
                exited(&message["id"], exit(reply.map_err(Failure::from)))
            }
            Some("Interrupt") => {
                if let Some(call) = self.running.remove(&message["requestId"].to_string()) {
                    call.abort();
                }
                self.library
                    .unsubscribe(&self.sender, &message["requestId"]);
                return;
            }
            // Acknowledgements of changes sent.
            _ => return,
        };
        // It fails only once the way out has ended, and that ends this too.
        let _ = self.sender.send(response);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.library.unsubscribe_all(&self.sender);
    }
}

pub async fn serve<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    library: Rc<Library>,
    caller: Caller,
) -> io::Result<()> {
    let (mut input, mut output) = tokio::io::split(stream);
    let (sender, mut outgoing) = unbounded_channel::<Value>();
    let mut session = Session::new(library, sender, caller);
    let write = async {
        write_frame(&mut output, &json!([0])).await?;
        while let Some(response) = outgoing.recv().await {
            write_frame(&mut output, &json!([1, response])).await?;
        }
        Ok(())
    };
    let read = async {
        loop {
            let mut envelope = read_frame(&mut input, MAX_FRAME_BYTES).await?;
            if envelope[0] == 1 {
                return Ok(());
            }
            session.receive(envelope[1].take());
        }
    };
    tokio::select! {
        ended = read => ended,
        ended = write => ended,
    }
}
