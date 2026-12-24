//! Fetches pages and pictures from the web, as `packages/ingestion/src/http.ts` and
//! `packages/ingestion/src/image-download.ts` do. Every address is one a page or a user named,
//! so each hop has to be on the public internet, by its name and by where that name leads.

use crate::pictures;
use crate::public::{is_public, web_url};
use crate::worker::Stopped;
use base64::prelude::{Engine, BASE64_STANDARD};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::{
    HeaderMap, ACCEPT, ACCEPT_LANGUAGE, CONTENT_TYPE, LOCATION, RETRY_AFTER, USER_AGENT,
};
use reqwest::{redirect, Client, Response, StatusCode};
use serde_json::{json, Value};
use std::cell::OnceCell;
use std::sync::Arc;
use std::time::Duration;
use url::Url;

const MOST_REDIRECTS: usize = 5;
pub const AGENT: &str = "inkling/0.1 (+local article capture)";
/// The waits before the second and third tries at an answer that may pass.
const RETRIES: [Duration; 2] = [Duration::from_millis(250), Duration::from_millis(500)];
const PICTURES: &str = "image/*";
const MEGABYTE: usize = 1024 * 1024;

/// What a download is for, which says how long and how large it may be.
pub struct Purpose<'a> {
    pub within: Duration,
    pub most_bytes: usize,
    /// The only hosts it may come from, when they are known.
    pub hosts: Option<&'a [&'a str]>,
}

pub const POST: Purpose<'static> = Purpose {
    within: Duration::from_secs(15),
    most_bytes: 5 * MEGABYTE,
    hosts: Some(&["pbs.twimg.com"]),
};
pub const PAGE: Purpose<'static> = Purpose {
    within: Duration::from_secs(15),
    most_bytes: 5 * MEGABYTE,
    hosts: None,
};
pub const COVER: Purpose<'static> = Purpose {
    within: Duration::from_secs(20),
    most_bytes: 15 * MEGABYTE,
    hosts: None,
};
/// An image a user saves. The library refuses a larger file.
const SAVED: Purpose<'static> = Purpose {
    within: Duration::from_secs(30),
    most_bytes: 50 * MEGABYTE,
    hosts: None,
};

fn lasting(reason: &str) -> Stopped {
    Stopped::Failed {
        reason: reason.to_string(),
        permanent: true,
    }
}

fn passing(reason: &str) -> Stopped {
    reason.to_string().into()
}

const PRIVATE: &str = "Private network URLs are not supported.";

/// Looks names up, and connects to none that leads to the user's own network: such a name can
/// look public. The connection uses the very addresses checked here.
struct PublicNames;

impl Resolve for PublicNames {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found: Vec<_> = tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            if found.iter().any(|address| !is_public(address.ip())) {
                return Err(PRIVATE.into());
            }
            Ok(Box::new(found.into_iter()) as Addrs)
        })
    }
}

fn is_private(error: &reqwest::Error) -> bool {
    let mut cause = std::error::Error::source(error);
    while let Some(error) = cause {
        if error.to_string() == PRIVATE {
            return true;
        }
        cause = error.source();
    }
    false
}

fn is_transient(status: StatusCode) -> bool {
    matches!(status.as_u16(), 408 | 429 | 500 | 502 | 503 | 504)
}

/// How long the server asked to be left alone, as seconds or as a date.
fn asked_wait(headers: &HeaderMap) -> Option<Duration> {
    let asked = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    asked.parse().map(Duration::from_secs).ok().or_else(|| {
        let until = httpdate::parse_http_date(asked).ok()?;
        until.duration_since(std::time::SystemTime::now()).ok()
    })
}

pub struct Web {
    client: OnceCell<Client>,
    /// Where every request goes instead of the web, for the contract tests: a server there is
    /// asked for `/?url=` and the address.
    stand_in: Option<String>,
}

impl Web {
    pub fn new(stand_in: Option<String>) -> Self {
        Self {
            stand_in,
            client: OnceCell::new(),
        }
    }

    fn client(&self) -> Result<&Client, Stopped> {
        if let Some(client) = self.client.get() {
            return Ok(client);
        }
        let mut client = Client::builder()
            .redirect(redirect::Policy::none())
            .retry(reqwest::retry::never())
            .no_proxy();
        if self.stand_in.is_none() {
            client = client.dns_resolver(Arc::new(PublicNames));
        }
        let client = client
            .build()
            .map_err(|error| passing(&error.to_string()))?;
        Ok(self.client.get_or_init(|| client))
    }

    /// One hop's answer. Rate limits, gateway errors and dropped connections get two more tries.
    async fn answer(&self, url: &Url, accept: &str, agent: &str) -> Result<Response, Stopped> {
        let client = self.client()?;
        let target = match &self.stand_in {
            Some(server) => Url::parse_with_params(server, [("url", url.as_str())])
                .map_err(|error| passing(&error.to_string()))?,
            None => url.clone(),
        };
        let mut retries = RETRIES.into_iter();
        loop {
            let asked = client
                .get(target.clone())
                .header(ACCEPT, accept)
                .header(ACCEPT_LANGUAGE, "*")
                .header(USER_AGENT, agent);
            let answered = asked.send().await;
            let wait = match &answered {
                Ok(response) if !is_transient(response.status()) => None,
                Ok(response) => retries
                    .next()
                    .map(|wait| wait.max(asked_wait(response.headers()).unwrap_or_default())),
                Err(error) if is_private(error) => return Err(lasting(PRIVATE)),
                Err(_) => retries.next(),
            };
            match wait {
                Some(wait) => tokio::time::sleep(wait).await,
                None => {
                    return answered.map_err(|_| passing("The page could not be downloaded."));
                }
            }
        }
    }

    /// The first answer that is no redirect, and the address it came from.
    async fn follow(
        &self,
        url: &str,
        purpose: &Purpose<'_>,
        accept: &str,
        agent: &str,
    ) -> Result<(Response, Url), Stopped> {
        let mut next = web_url(url);
        for _ in 0..=MOST_REDIRECTS {
            let url = next.ok_or_else(|| lasting(PRIVATE))?;
            let is_allowed = |hosts: &[&str]| url.host_str().is_some_and(|at| hosts.contains(&at));
            if !purpose.hosts.is_none_or(is_allowed) {
                return Err(lasting("The address is not on this request's host list."));
            }
            let response = self.answer(&url, accept, agent).await?;
            if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
                return Ok((response, url));
            }
            let location = response.headers().get(LOCATION);
            let location = location
                .and_then(|location| std::str::from_utf8(location.as_bytes()).ok())
                .and_then(|location| url.join(location).ok())
                .ok_or_else(|| passing("The page returned an invalid redirect destination."))?;
            next = web_url(location.as_str());
        }
        Err(passing("The page redirected too many times."))
    }

    /// A picture's bytes, or `None` when the address answers with anything else.
    pub async fn picture(
        &self,
        url: &str,
        purpose: &Purpose<'_>,
    ) -> Result<Option<Vec<u8>>, Stopped> {
        let fetched = async {
            let (response, _) = self.follow(url, purpose, PICTURES, AGENT).await?;
            if !response.status().is_success() || !kind(&response).starts_with("image/") {
                return Ok(None);
            }
            let bytes = read(response, purpose.most_bytes).await?;
            Ok(pictures::extension(&bytes).is_some().then_some(bytes))
        };
        tokio::time::timeout(purpose.within, fetched)
            .await
            .map_err(|_| passing("The page took too long to download."))?
    }

    /// A page's text, or `None` in its place when the address answers with a file that is no page.
    pub async fn page(
        &self,
        url: &str,
        purpose: &Purpose<'_>,
        accept: &str,
        agent: &str,
    ) -> Result<Page, Stopped> {
        let fetched = async {
            let (response, url) = self.follow(url, purpose, accept, agent).await?;
            let status = response.status();
            if !status.is_success() {
                // A page that refuses or no longer exists answers the same way a minute later.
                return Err(Stopped::Failed {
                    reason: format!("The page returned HTTP {}.", status.as_u16()),
                    permanent: status.is_client_error() && !is_transient(status),
                });
            }
            let content_type = kind(&response);
            let is_page = content_type.is_empty()
                || content_type.contains("text/html")
                || content_type.contains("application/xhtml+xml")
                || content_type.starts_with("text/plain")
                || accept == JSON;
            let text = if is_page {
                let bytes = read(response, purpose.most_bytes).await?;
                let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
                Some(String::from_utf8_lossy(bytes).into_owned())
            } else {
                None
            };
            Ok(Page {
                url: url.into(),
                content_type,
                text,
            })
        };
        tokio::time::timeout(purpose.within, fetched)
            .await
            .map_err(|_| passing("The page took too long to download."))?
    }

    /// The image an `inkling://` link names, as a file to save.
    pub async fn image_file(&self, url: &str) -> Result<Value, Stopped> {
        let fetched = async {
            let (response, url) = self.follow(url, &SAVED, PICTURES, AGENT).await?;
            let status = response.status();
            if !status.is_success() {
                let status = status.as_u16();
                return Err(passing(&format!("The image returned HTTP {status}.")));
            }
            let kind = kind(&response);
            let kind = kind.split(';').next().unwrap_or_default().trim();
            if !kind.starts_with("image/") {
                return Err(passing("The link does not point to an image."));
            }
            let bytes = read(response, SAVED.most_bytes).await?;
            let name = url.path().split('/').rfind(|part| !part.is_empty());
            let name: String = name.unwrap_or("image").chars().take(80).collect();
            Ok(json!({
                "fileName": name,
                "mimeType": kind,
                "bytes": BASE64_STANDARD.encode(bytes),
            }))
        };
        tokio::time::timeout(SAVED.within, fetched)
            .await
            .map_err(|_| passing("The image took too long to download."))?
    }
}

pub const HTML: &str = "text/html,application/xhtml+xml;q=0.9,text/plain;q=0.5";
pub const JSON: &str = "application/json";

pub struct Page {
    /// Where the last redirect led.
    pub url: String,
    pub content_type: String,
    pub text: Option<String>,
}

fn kind(response: &Response) -> String {
    let kind = response.headers().get(CONTENT_TYPE);
    let kind = kind.and_then(|kind| kind.to_str().ok()).unwrap_or_default();
    kind.to_ascii_lowercase()
}

/// Stops reading as soon as the answer passes the limit, whatever length it claimed.
async fn read(mut response: Response, most_bytes: usize) -> Result<Vec<u8>, Stopped> {
    let too_large = || lasting("The downloaded page is larger than the ingestion limit.");
    if response
        .content_length()
        .is_some_and(|length| length > most_bytes as u64)
    {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) if bytes.len() + chunk.len() > most_bytes => return Err(too_large()),
            Ok(Some(chunk)) => bytes.extend_from_slice(&chunk),
            Ok(None) => return Ok(bytes),
            Err(_) => return Err(passing("The page could not be read.")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nand the rest";

    /// Answers each request in turn with the next of these, and says what was asked for.
    fn serve(answers: Vec<Vec<u8>>) -> (Web, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let stand_in = Some(format!("http://{}/", listener.local_addr().unwrap()));
        let served = std::thread::spawn(move || {
            let serve = |answer: Vec<u8>| {
                let (mut socket, _) = listener.accept().unwrap();
                let mut request = [0; 4096];
                let length = socket.read(&mut request).unwrap();
                // Whoever has read enough hangs up.
                let _ = socket.write_all(&answer);
                let request = String::from_utf8_lossy(&request[..length]).into_owned();
                let line = request.lines().next().unwrap();
                let asked = line.split(' ').nth(1).unwrap().trim_start_matches("/?url=");
                percent_encoding::percent_decode_str(asked)
                    .decode_utf8()
                    .unwrap()
                    .into_owned()
            };
            answers.into_iter().map(serve).collect()
        });
        (Web::new(stand_in), served)
    }

    fn answer(head: &str, body: &[u8]) -> Vec<u8> {
        let head = format!("HTTP/1.1 {head}\r\nconnection: close\r\n\r\n");
        [head.as_bytes(), body].concat()
    }

    fn permanent<T>(result: Result<T, Stopped>) -> bool {
        match result {
            Err(Stopped::Failed { permanent, .. }) => permanent,
            _ => panic!("it did not fail"),
        }
    }

    #[tokio::test]
    async fn every_hop_is_checked() {
        let to = |location: &str| answer(&format!("302 Found\r\nlocation: {location}"), b"");
        let picture = answer("200 OK\r\ncontent-type: image/png", PNG);
        let (web, asked) = serve(vec![to("/moved.png"), picture]);
        let found = web.picture("https://example.com/a.png", &PAGE).await;
        assert_eq!(found.unwrap().unwrap(), PNG);
        assert_eq!(
            asked.join().unwrap(),
            ["https://example.com/a.png", "https://example.com/moved.png"]
        );
        for inside in [
            "http://127.0.0.1/",
            "http://router.local/",
            "file:///etc/passwd",
        ] {
            let (web, asked) = serve(vec![to(inside)]);
            assert!(permanent(
                web.picture("https://example.com/a.png", &PAGE).await
            ));
            assert_eq!(asked.join().unwrap().len(), 1);
        }
        let (web, _) = serve(vec![to("https://example.com/b.jpg")]);
        assert!(permanent(
            web.picture("https://pbs.twimg.com/a.jpg", &POST).await
        ));
        let (web, asked) = serve(vec![to("/again.png"); MOST_REDIRECTS + 1]);
        assert!(!permanent(
            web.picture("https://example.com/a.png", &PAGE).await
        ));
        assert_eq!(asked.join().unwrap().len(), MOST_REDIRECTS + 1);
    }

    #[tokio::test]
    async fn a_name_that_leads_home_is_refused() {
        let web = Web::new(None);
        // `localhost` is refused by name, so this asks the resolver itself.
        let name: Name = "localhost".parse().unwrap();
        assert!(PublicNames.resolve(name).await.is_err());
        assert!(permanent(web.picture("http://[::1]/a.png", &PAGE).await));
        assert!(permanent(
            web.picture("https://user:word@example.com/a.png", &PAGE)
                .await
        ));
    }

    #[tokio::test]
    async fn what_is_no_picture_or_is_too_large_is_left() {
        let whole =
            |kind: &str, body: &[u8]| answer(&format!("200 OK\r\ncontent-type: {kind}"), body);
        for left in [
            whole("text/html", PNG),
            whole("image/svg+xml", b"<svg/>"),
            answer("404 Not Found\r\ncontent-type: image/png", PNG),
        ] {
            let (web, _) = serve(vec![left]);
            let found = web.picture("https://example.com/a.png", &PAGE).await;
            assert!(found.unwrap().is_none());
        }
        let small = Purpose {
            most_bytes: PNG.len() - 1,
            ..PAGE
        };
        // Of a length it does not say.
        let (web, _) = serve(vec![whole("image/png", PNG)]);
        assert!(permanent(
            web.picture("https://example.com/a.png", &small).await
        ));
    }

    #[tokio::test]
    async fn a_busy_server_is_asked_again() {
        let busy = answer("503 Busy", b"");
        let picture = answer("200 OK\r\ncontent-type: image/png", PNG);
        let (web, asked) = serve(vec![busy, Vec::new(), picture]);
        let found = web.picture("https://example.com/a.png", &PAGE).await;
        assert_eq!(found.unwrap().unwrap(), PNG);
        assert_eq!(asked.join().unwrap().len(), 3);
        // Asked to wait longer than the picture may take.
        let later = answer("429 Slow down\r\nretry-after: 60", b"");
        let (web, _) = serve(vec![later]);
        let hurried = Purpose {
            within: Duration::from_millis(400),
            ..PAGE
        };
        assert!(!permanent(
            web.picture("https://example.com/a.png", &hurried).await
        ));
    }

    #[tokio::test]
    async fn an_image_to_save_is_named_by_its_address() {
        let picture = answer("200 OK\r\ncontent-type: image/PNG; q=1", PNG);
        let (web, _) = serve(vec![picture]);
        let file = web.image_file("https://example.com/photos/one.png?w=2");
        assert_eq!(
            file.await.unwrap(),
            json!({
                "fileName": "one.png",
                "mimeType": "image/png",
                "bytes": BASE64_STANDARD.encode(PNG),
            })
        );
    }
}
