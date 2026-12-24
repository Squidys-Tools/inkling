//! What arrives from outside the app, as `apps/desktop/src/capture` reads and saves it: a page,
//! a quote, an image or a note, from the browser extension or the inbox folder.

use crate::cards::utf16_prefix;
use crate::database::Library;
use crate::files;
use crate::log;
use crate::public;
use crate::rpc::Failure;
use crate::text::{non_empty, trim};
use crate::worker::Stopped;
use crate::writes::{capture_url, create_note, create_quote};
use serde_json::{json, Value};
use std::rc::Rc;
use std::time::{Duration, Instant};
use url::Url;

pub const MAX_JSON_BYTES: usize = 5 * 1024 * 1024;
const MAX_PAGE_HTML_BYTES: usize = 2 * 1024 * 1024;

pub enum Capture {
    Page {
        url: String,
        title: Option<String>,
    },
    Quote {
        url: String,
        selection: String,
        attribution: String,
    },
    Image {
        page: String,
        image: String,
    },
    Note(String),
}

pub struct Saved {
    pub id: String,
    /// The library had it, so nothing new was saved.
    pub is_existing: bool,
}

const FIELDS: [&str; 9] = [
    "url",
    "title",
    "defuddledHtml",
    "text",
    "selection",
    "attribution",
    "imageUrl",
    "alt",
    "kind",
];

/// Whether each field is there with the right type, or not at all.
fn is_payload(given: &Value) -> bool {
    let version = given["version"].as_f64();
    given.is_object()
        && version.is_some_and(|version| version.fract() == 0.0 && (0.0..=255.0).contains(&version))
        && given["kind"].is_string()
        && FIELDS
            .iter()
            .all(|field| given.get(field).is_none_or(Value::is_string))
        && ["author", "publishedDate"].iter().all(|field| {
            given
                .get(field)
                .is_none_or(|value| value.is_string() || value.is_null())
        })
        && given.get("imageUrls").is_none_or(|urls| {
            urls.as_array()
                .is_some_and(|urls| urls.iter().all(Value::is_string))
        })
}

fn page_url(input: &str) -> Result<Url, &'static str> {
    let given = trim(input);
    if given.is_empty() || given.len() > 8_192 {
        return Err("url must be 1-8192 characters");
    }
    let url = Url::parse(given).map_err(|_| "url could not be parsed")?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("only HTTP and HTTPS URLs can be saved");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("url must not contain credentials");
    }
    Ok(url)
}

/// `validateCapturePayload` in `payload.ts`. Every field is checked again here, whatever the
/// sender says it checked.
pub fn read(given: &Value) -> Result<Capture, String> {
    if !is_payload(given) {
        return Err("request body must be a JSON capture object".into());
    }
    if given["version"].as_f64() != Some(1.0) {
        return Err("unsupported payload version".into());
    }
    let field = |name: &str| given[name].as_str();
    let kind = field("kind").unwrap_or_default();
    if kind == "note" {
        let text = field("text").filter(|text| !trim(text).is_empty());
        return Ok(Capture::Note(text.ok_or("a note needs text")?.to_string()));
    }
    let url = field("url")
        .filter(|url| !url.is_empty())
        .ok_or("url is required")?;
    let url = page_url(url)?;
    match kind {
        "quote" => {
            let selection = non_empty(field("selection")).ok_or("a quote needs selected text")?;
            let host = url.host_str().unwrap_or_default();
            let by = non_empty(field("attribution"))
                .unwrap_or_else(|| host.strip_prefix("www.").unwrap_or(host));
            Ok(Capture::Quote {
                url: url.to_string(),
                selection: utf16_prefix(selection, 1_500).to_string(),
                attribution: utf16_prefix(by, 240).to_string(),
            })
        }
        "image" => {
            // The app downloads this address, so it must name a public host like an image link does.
            let image = public::web_url(field("imageUrl").unwrap_or_default())
                .ok_or("imageUrl must be a public http(s) URL")?;
            Ok(Capture::Image {
                page: url.into(),
                image: image.into(),
            })
        }
        "page" => {
            if field("defuddledHtml").is_some_and(|html| html.len() > MAX_PAGE_HTML_BYTES) {
                return Err("content exceeds the payload size limit".into());
            }
            for (name, most) in [("author", 240), ("publishedDate", 64)] {
                if field(name).is_some_and(|value| trim(value).len() > most) {
                    return Err(format!("{name} must be at most {most} characters"));
                }
            }
            // A blank title stays out, so the library takes the page's own once it fetches it.
            let title = non_empty(field("title")).map(|title| title.chars().take(500).collect());
            Ok(Capture::Page {
                url: url.into(),
                title,
            })
        }
        _ => Err("unsupported payload kind".into()),
    }
}

impl Capture {
    pub fn kind(&self) -> &'static str {
        match self {
            Capture::Page { .. } => "url",
            Capture::Quote { .. } => "quote",
            Capture::Image { .. } => "image",
            Capture::Note(_) => "note",
        }
    }

    /// The page it came from.
    pub fn page(&self) -> Option<&str> {
        match self {
            Capture::Page { url, .. } | Capture::Quote { url, .. } => Some(url),
            Capture::Image { page, .. } => Some(page),
            Capture::Note(_) => None,
        }
    }
}

pub async fn save(
    library: &Rc<Library>,
    capture: &Capture,
    source: &str,
) -> Result<Saved, Failure> {
    let started = Instant::now();
    let item = match capture {
        Capture::Page { url, title } => capture_url(
            library,
            &json!({ "sourceUrl": url, "title": title, "captureSource": source }),
        )?,
        Capture::Quote {
            url,
            selection,
            attribution,
        } => create_quote(
            library,
            &json!({
                "body": selection,
                "attribution": attribution,
                "sourceUrl": url,
                "metadata": { "captureSource": source },
            }),
        )?,
        Capture::Note(text) => create_note(
            library,
            &json!({ "body": text, "metadata": { "captureSource": source } }),
        )?,
        Capture::Image { page, image } => save_image(library, page, image, source).await?,
    };
    let is_existing = item["existing"] == true;
    log::info(
        "saved from outside the app",
        json!({
            "kind": capture.kind(),
            "alreadyHere": is_existing.then_some(true),
            "took": started.elapsed().as_millis() as u64,
        }),
    );
    Ok(Saved {
        id: item["id"].as_str().unwrap_or_default().to_string(),
        is_existing,
    })
}

/// How long the worker has to be there, and then to answer, which it does within 30 seconds.
const WORKER_WAIT: Duration = Duration::from_secs(5);
const DOWNLOAD: Duration = Duration::from_secs(35);

async fn save_image(
    library: &Rc<Library>,
    page: &str,
    image: &str,
    source: &str,
) -> Result<Value, Failure> {
    let worker = &library.worker;
    let download = async {
        let late = |_| Stopped::from("it took too long".to_string());
        tokio::time::timeout(WORKER_WAIT, worker.connected())
            .await
            .map_err(late)?;
        let asked = worker.ask("downloadImage", json!({ "url": image }));
        tokio::time::timeout(DOWNLOAD, asked).await.map_err(late)?
    };
    let whole_page = || {
        capture_url(
            library,
            &json!({ "sourceUrl": page, "captureSource": source }),
        )
    };
    match download.await {
        Ok(mut file) => {
            file["kind"] = json!("image");
            match files::save(library, &mut file).await {
                // Looking at these bytes proved they are not an image before anything was stored.
                Err(failure) if failure.code == files::NOT_AN_IMAGE.code => Ok(whole_page()?),
                saved => saved,
            }
        }
        Err(stopped) => {
            let reason = match stopped {
                Stopped::Postponed => "the worker is not running".to_string(),
                Stopped::Failed { reason, .. } => reason,
            };
            log::failed(
                "an image could not be downloaded, so its page was saved",
                &reason,
            );
            // Hotlink protection or a non-image answer: the page itself is still worth keeping.
            Ok(whole_page()?)
        }
    }
}
