//! Reads a saved page, in a process per page. The process asks this service for its downloads,
//! which checks where each address leads.

mod article;
mod book;
mod dates;
mod embeds;
mod json_ld;
mod markup;
mod video;
mod x_post;

pub use video::video;

use crate::database::Library;
use crate::download::{Page, Purpose, AGENT, HTML, JSON};
use crate::log;
use crate::queue::Stopped;
use crate::reader::{self, hear, say, Reader};
use crate::text::{self, decode_entities, non_empty};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::process::ExitCode;
use std::sync::LazyLock;
use std::time::Duration;
use url::Url;

pub const READ_PAGE: &str = "--read-page";

/// Only the very largest pages take longer.
const LONGEST: Duration = Duration::from_secs(150);
const MOST_BYTES: usize = 8 * 1024 * 1024;
/// Pages nest deeply, and each level is a call.
const STACK: usize = 32 * 1024 * 1024;

/// What the page holds. One that its reader cannot get through still gives its title.
pub async fn read(library: &Library, url: &str) -> Result<Value, Stopped> {
    let mut first = None;
    let answered = tokio::time::timeout(LONGEST, ask(library, url, &mut first)).await;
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
async fn ask(library: &Library, url: &str, first: &mut Option<Value>) -> Result<Value, String> {
    let mut reader = Reader::start(&[READ_PAGE.as_ref()])?;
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
pub fn read_here() -> ExitCode {
    reader::run(STACK, || {
        let asked = hear()?;
        let read = match article::read(asked["url"].as_str()?, Loader(&ask_service)) {
            Ok(article) => json!({ "article": article }),
            Err(Stopped { reason, permanent }) => {
                json!({ "error": reason, "permanent": permanent })
            }
        };
        say(&json!({ "read": read }))
    })
}

type Answer = Result<Value, Stopped>;

/// Has the service download something, and waits for it.
fn ask_service(request: &Value) -> Option<Value> {
    say(&json!({ "download": request }))?;
    hear()
}

/// Gets what a page's reader asks for.
#[derive(Clone, Copy)]
struct Loader<'a>(&'a dyn Fn(&Value) -> Option<Value>);

struct Limits<'a> {
    within: Duration,
    agent: Option<&'a str>,
    hosts: Option<&'a [&'a str]>,
}

impl Default for Limits<'_> {
    fn default() -> Self {
        Self {
            within: Duration::from_secs(15),
            agent: None,
            hosts: None,
        }
    }
}

struct Loaded {
    /// Where the last redirect led.
    url: String,
    kind: String,
    html: Option<String>,
}

impl Loader<'_> {
    fn load(self, kind: &str, url: &str, limits: &Limits<'_>) -> Result<Loaded, Stopped> {
        let answer = self.0(&json!({
            "kind": kind,
            "url": url,
            "timeoutMs": limits.within.as_millis() as u64,
            "maxBytes": MOST_BYTES,
            "userAgent": limits.agent,
            "hosts": limits.hosts,
        }));
        let answer = answer.ok_or_else(|| "the service is gone".to_string())?;
        let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
        let page = &answer["page"];
        if page.is_null() {
            return Err(Stopped {
                reason: text(&answer["error"]),
                permanent: answer["permanent"] == true,
            });
        }
        Ok(Loaded {
            url: text(&page["fetchedUrl"]),
            kind: text(&page["contentType"]),
            html: page["html"].as_str().map(String::from),
        })
    }

    fn page(self, url: &str, limits: &Limits<'_>) -> Result<Loaded, Stopped> {
        self.load("page", url, limits)
    }

    /// Null when the address gives no JSON.
    fn json(self, url: &str, limits: &Limits<'_>) -> Value {
        let loaded = self.load("json", url, limits).ok();
        let text = loaded.and_then(|loaded| loaded.html);
        let value = text.and_then(|text| text::read_json(text.as_bytes()).ok());
        value.unwrap_or_default()
    }
}

/// `normalizeText` in `packages/ingestion/src/url.ts`.
fn words(text: &str) -> String {
    text::words(text).collect::<Vec<_>>().join(" ")
}

fn given_text(value: &Value) -> Option<String> {
    non_empty(value.as_str()).map(String::from)
}

/// Each once, in the order they come.
fn unique(values: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let values = values.into_iter().filter(|value| !value.is_empty());
    values.filter(|value| seen.insert(value.clone())).collect()
}

/// Where a link on a page leads, if out to the web: `normalizeHttpUrl` in
/// `packages/ingestion/src/url.ts`.
fn address(link: &str, page_url: &str) -> Option<String> {
    let link = non_empty(Some(link)).filter(|link| !link.starts_with('#'))?;
    let mut url = Url::parse(page_url).ok()?.join(link).ok()?;
    let has_credentials =
        !url.username().is_empty() || !url.password().unwrap_or_default().is_empty();
    let is_web = matches!(url.scheme(), "http" | "https") && !has_credentials;
    if !is_web || url.host_str().is_none_or(str::is_empty) {
        return None;
    }
    url.set_fragment(None);
    Some(url.into())
}

/// What a `<meta>` is about, in lower case.
fn meta_name(page: &markup::Markup, node: ego_tree::NodeId) -> String {
    let name = page.attribute(node, "property");
    let name = name.or_else(|| page.attribute(node, "name"));
    name.unwrap_or_default().to_lowercase()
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
