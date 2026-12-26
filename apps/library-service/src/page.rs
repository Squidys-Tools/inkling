//! Reads a saved page with the app's own reader, `packages/ingestion/src/page-reader`, in V8, in a
//! process per page. The process asks this service for its downloads, which checks where each
//! address leads.

use crate::database::Library;
use crate::download::{Page, Purpose, AGENT, HTML, JSON};
use crate::log;
use crate::queue::Stopped;
use crate::reader::{self, hear, say, Reader};
use crate::text::{decode_entities, non_empty};
use regex::Regex;
use serde_json::{json, Value};
use std::path::Path;
use std::process::ExitCode;
use std::sync::LazyLock;
use std::time::Duration;
use url::{quirks, Url};

pub const READ_PAGE: &str = "--read-page";

/// Only the very largest pages take longer.
const LONGEST: Duration = Duration::from_secs(600);
const MOST_MEMORY: usize = 3 * 1024 * 1024 * 1024;
/// Pages nest deeply, and each level is a call.
const STACK: usize = 32 * 1024 * 1024;

/// What the page holds. One that its reader cannot get through still gives its title.
pub async fn read(library: &Library, url: &str) -> Result<Value, Stopped> {
    let script = library.programs.page_reader.as_ref();
    let script = script.ok_or_else(|| "inkling has no reader for pages".to_string())?;
    let mut first = None;
    let answered = tokio::time::timeout(LONGEST, ask(library, script, url, &mut first)).await;
    let failure = match answered {
        Ok(Ok(mut answer)) => {
            return match answer["error"].take() {
                Value::String(reason) => Err(Stopped {
                    reason,
                    permanent: answer["permanent"] == true,
                }),
                _ => Ok(answer["article"].take()),
            };
        }
        Ok(Err(error)) => error,
        Err(_) => "it took too long".to_string(),
    };
    log::failed("a page could not be read", &failure);
    let page = first.ok_or(failure)?;
    Ok(json!({
        "canonicalUrl": page["fetchedUrl"],
        "title": title(page["html"].as_str().unwrap_or_default()),
    }))
}

fn title(html: &str) -> Option<String> {
    static TITLE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)<title(?:\s[^>]*)?>(.*?)</title").expect("a valid pattern")
    });
    let words = TITLE.captures(html)?[1].to_string();
    let words = decode_entities(&words);
    non_empty(Some(&words)).map(|words| words.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Also leaves the first page that arrives in `first`.
async fn ask(
    library: &Library,
    script: &Path,
    url: &str,
    first: &mut Option<Value>,
) -> Result<Value, String> {
    let mut reader = Reader::start(&[READ_PAGE.as_ref(), script.as_ref()])?;
    reader.say(&json!({ "url": url })).await?;
    loop {
        let mut message = reader.hear().await?;
        if message["download"].is_null() {
            return Ok(message["read"].take());
        }
        let mut answer = download(library, &message["download"]).await;
        reader.say(&answer).await?;
        if first.is_none() && answer["page"].is_object() {
            *first = Some(answer["page"].take());
        }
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
        Err(Stopped { reason, permanent }) => {
            json!({ "error": reason, "permanent": permanent })
        }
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
    let script = String::from_utf8(script).map_err(|error| error.to_string())?;
    v8::V8::set_flags_from_string(&format!("--stack-size={}", STACK / 1024));
    v8::V8::initialize_platform(v8::new_default_platform(0, false).make_shared());
    v8::V8::initialize();
    let limits = v8::CreateParams::default().heap_limits(0, MOST_MEMORY);
    let isolate = &mut v8::Isolate::new(limits);
    v8::scope!(let scope, isolate);
    let context = v8::Context::new(scope, v8::ContextOptions::default());
    let scope = &mut v8::ContextScope::new(scope, context);
    v8::tc_scope!(let scope, scope);
    let read = read_in(scope, context, &script, url);
    let read = read.ok_or_else(|| match scope.exception() {
        Some(thrown) => thrown.to_rust_string_lossy(scope),
        None => "the reader gave no answer".to_string(),
    })?;
    serde_json::from_str(&read).map_err(|error| error.to_string())
}

/// What the script's `readPage` answers, or `None` with the exception left for the caller.
fn read_in(
    scope: &mut v8::PinScope,
    context: v8::Local<v8::Context>,
    script: &str,
    url: &str,
) -> Option<String> {
    let globals = context.global(scope);
    let name = v8::String::new(scope, "parseUrl")?;
    let parse = v8::Function::new(scope, parse_url_for)?;
    globals.set(scope, name.into(), parse.into())?;
    let name = v8::String::new(scope, "download")?;
    let download = v8::Function::new(scope, download_for)?;
    globals.set(scope, name.into(), download.into())?;

    let script = v8::String::new(scope, script)?;
    v8::Script::compile(scope, script, None)?.run(scope)?;
    let name = v8::String::new(scope, "readPage")?;
    let read: v8::Local<v8::Function> = globals.get(scope, name.into())?.try_into().ok()?;
    let url = v8::String::new(scope, url)?;
    let read = read.call(scope, globals.into(), &[url.into()])?;
    let read: v8::Local<v8::Promise> = read.try_into().ok()?;
    // Every download is waited for where it is asked for, so nothing is left to come after this.
    scope.perform_microtask_checkpoint();
    let answer = read.result(scope);
    if read.state() != v8::PromiseState::Fulfilled {
        scope.throw_exception(answer);
        return None;
    }
    Some(answer.to_rust_string_lossy(scope))
}

/// Has the service download something, and waits for it.
fn download_for(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    mut answers: v8::ReturnValue,
) {
    let request = arguments.get(0).to_rust_string_lossy(scope);
    let request: Option<Value> = serde_json::from_str(&request).ok();
    let answer = request
        .and_then(|request| say(&json!({ "download": request })))
        .and_then(|()| hear())
        .and_then(|answer| v8::String::new(scope, &answer.to_string()));
    match answer {
        Some(answer) => answers.set(answer.into()),
        None => {
            if let Some(gone) = v8::String::new(scope, "the service is gone") {
                let gone = v8::Exception::error(scope, gone);
                scope.throw_exception(gone);
            }
        }
    }
}

fn parse_url_for(
    scope: &mut v8::PinScope,
    arguments: v8::FunctionCallbackArguments,
    mut answers: v8::ReturnValue,
) {
    let mut given = (0..4).map(|index| {
        let given = arguments.get(index);
        (!given.is_undefined()).then(|| given.to_rust_string_lossy(scope))
    });
    let address = given.next().flatten().unwrap_or_default();
    let [base, part, value] = std::array::from_fn(|_| given.next().flatten());
    let Some(parts) = parse_url(address, base, part, value) else {
        return;
    };
    let parts: Option<Vec<v8::Local<v8::Value>>> = parts
        .iter()
        .map(|part| Some(v8::String::new(scope, part)?.into()))
        .collect();
    if let Some(parts) = parts {
        answers.set(v8::Array::new_with_elements(scope, &parts).into());
    }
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

#[cfg(test)]
mod tests {
    use super::title;

    #[test]
    fn a_page_that_cannot_be_read_still_has_its_title() {
        let page = "<head><TITLE data-x='1'>\n Tom &amp; Ana\n  at sea </title><title>no</title>";
        assert_eq!(title(page).as_deref(), Some("Tom & Ana at sea"));
        assert_eq!(title("<title> </title>"), None);
        assert_eq!(title("{}"), None);
    }
}
