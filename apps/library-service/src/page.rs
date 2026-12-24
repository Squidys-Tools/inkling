//! Reads a saved page with the app's own reader, `packages/ingestion/src/page-reader`, in a small
//! JavaScript engine, in a process per page. The process asks this service for its downloads,
//! which checks where each address leads.

use crate::database::Library;
use crate::download::{Page, Purpose, AGENT, HTML, JSON};
use crate::log;
use crate::reader::{self, hear, say, Reader};
use crate::worker::Stopped;
use rquickjs::{CatchResultExt, Context, Ctx, Exception, Function, Promise, Runtime};
use serde_json::{json, Value};
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;
use url::{quirks, Url};

pub const READ_PAGE: &str = "--read-page";

/// The largest pages take longer than this here, and the worker's faster engine gets those.
const LONGEST: Duration = Duration::from_secs(60);
const MOST_MEMORY: usize = 768 * 1024 * 1024;
/// Pages nest deeply, and each level is a call.
const STACK: usize = 32 * 1024 * 1024;

/// What the page holds, or `None` when only the worker might be able to read it.
pub async fn read(library: &Library, url: &str) -> Result<Option<Value>, Stopped> {
    let Some(script) = &library.programs.page_reader else {
        return Ok(None);
    };
    let answered = tokio::time::timeout(LONGEST, ask(library, script, url)).await;
    let mut answer = match answered {
        Ok(Ok(answer)) => answer,
        Ok(Err(error)) => {
            log::failed("a page could not be read here", &error);
            return Ok(None);
        }
        Err(_) => {
            log::warn("a page took too long to read here", json!({}));
            return Ok(None);
        }
    };
    match answer["error"].take() {
        Value::String(reason) => Err(Stopped::Failed {
            reason,
            permanent: answer["permanent"] == true,
        }),
        _ => Ok(Some(answer["article"].take())),
    }
}

async fn ask(library: &Library, script: &Path, url: &str) -> Result<Value, String> {
    let mut reader = Reader::start(&[READ_PAGE.as_ref(), script.as_ref()])?;
    reader.say(&json!({ "url": url })).await?;
    loop {
        let mut message = reader.hear().await?;
        if message["download"].is_null() {
            return Ok(message["read"].take());
        }
        let answer = download(library, &message["download"]).await;
        reader.say(&answer).await?;
    }
}

async fn download(library: &Library, request: &Value) -> Value {
    let number = |name: &str| request[name].as_u64().unwrap_or_default();
    let hosts: Option<Vec<_>> = request["hosts"]
        .as_array()
        .map(|hosts| hosts.iter().filter_map(Value::as_str).collect());
    let purpose = Purpose {
        within: Duration::from_millis(number("timeoutMs")),
        most_bytes: number("maxBytes") as usize,
        hosts: hosts.as_deref(),
    };
    let accept = if request["kind"] == "json" {
        JSON
    } else {
        HTML
    };
    let agent = request["userAgent"].as_str().unwrap_or(AGENT);
    let url = request["url"].as_str().unwrap_or_default();
    match library.internet.page(url, &purpose, accept, agent).await {
        Ok(Page {
            url,
            content_type,
            text,
        }) => json!({
            "page": { "fetchedUrl": url, "contentType": content_type, "html": text },
        }),
        Err(Stopped::Failed { reason, permanent }) => {
            json!({ "error": reason, "permanent": permanent })
        }
        Err(Stopped::Postponed) => json!({ "error": "called off", "permanent": false }),
    }
}

/// The process's own side: reads one page, and leaves.
pub fn read_here(script: Option<&Path>) -> ExitCode {
    let Some(script) = script.and_then(|script| std::fs::read(script).ok()) else {
        return ExitCode::FAILURE;
    };
    // The engine stops at its own limit before the thread's stack ends.
    reader::run(STACK + STACK / 4, move || {
        let asked = hear()?;
        let read = run(script, asked["url"].as_str()?).ok()?;
        say(&json!({ "read": read }))
    })
}

fn run(script: Vec<u8>, url: &str) -> Result<Value, String> {
    let words = |error: rquickjs::Error| error.to_string();
    let runtime = Runtime::new().map_err(words)?;
    runtime.set_memory_limit(MOST_MEMORY);
    runtime.set_max_stack_size(STACK);
    let context = Context::full(&runtime).map_err(words)?;
    context.with(|context| {
        let read = || {
            let globals = context.globals();
            globals.set("parseUrl", Function::new(context.clone(), parse_url)?)?;
            globals.set("download", Function::new(context.clone(), ask_for)?)?;
            context.eval::<(), _>(script)?;
            let read: Function = globals.get("readPage")?;
            read.call::<_, Promise>((url,))?.finish::<String>()
        };
        let read = read().catch(&context).map_err(|error| error.to_string())?;
        serde_json::from_str(&read).map_err(|error| error.to_string())
    })
}

/// Has the service download something, and waits for it.
fn ask_for(context: Ctx<'_>, request: String) -> rquickjs::Result<String> {
    let request: Option<Value> = serde_json::from_str(&request).ok();
    let answer = request
        .and_then(|request| say(&json!({ "download": request })))
        .and_then(|()| hear());
    let gone = || Exception::throw_message(&context, "the service is gone");
    Ok(answer.ok_or_else(gone)?.to_string())
}

/// The parts of an address that `globals.ts` lists, once `part` is `value`.
fn parse_url(
    address: String,
    base: Option<String>,
    part: Option<String>,
    value: Option<String>,
) -> Option<Vec<String>> {
    let mut url = match base {
        Some(base) => Url::parse(&base).ok()?.join(&address),
        None => Url::parse(&address),
    }
    .ok()?;
    if let (Some(part), Some(value)) = (part, value) {
        // One that does not fit leaves the address as it was, as browsers do.
        let _ = match part.as_str() {
            "href" => quirks::set_href(&mut url, &value).map_err(drop),
            "protocol" => quirks::set_protocol(&mut url, &value),
            "username" => quirks::set_username(&mut url, &value),
            "password" => quirks::set_password(&mut url, &value),
            "host" => quirks::set_host(&mut url, &value),
            "hostname" => quirks::set_hostname(&mut url, &value),
            "port" => quirks::set_port(&mut url, &value),
            "pathname" => {
                quirks::set_pathname(&mut url, &value);
                Ok(())
            }
            "search" => {
                quirks::set_search(&mut url, &value);
                Ok(())
            }
            "hash" => {
                quirks::set_hash(&mut url, &value);
                Ok(())
            }
            _ => Err(()),
        };
    }
    let parts = [
        quirks::href(&url),
        quirks::protocol(&url),
        quirks::username(&url),
        quirks::password(&url),
        quirks::host(&url),
        quirks::hostname(&url),
        quirks::port(&url),
        quirks::pathname(&url),
        quirks::search(&url),
        quirks::hash(&url),
        &quirks::origin(&url),
    ];
    Some(parts.map(str::to_string).to_vec())
}
