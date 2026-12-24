//! Web access: this library in a browser, as `packages/library/src/web-host.ts` serves it. It
//! gives out the renderer's page, the library's assets, and the library's calls over a WebSocket
//! at `/rpc`. Everything but the page itself needs the cookie that opening the sign-in link sets,
//! and the calls also need the page's own origin, so another site the user visits cannot drive
//! the library.

use crate::cards::Reply;
use crate::database::Library;
use crate::log;
use crate::rpc::Session;
use crate::socket::resolve;
use crate::text::read_json;
use base64::prelude::{Engine, BASE64_URL_SAFE_NO_PAD};
use futures_util::{stream, SinkExt, StreamExt};
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt, Empty, Limited, StreamBody};
use hyper::body::{Bytes, Frame, Incoming};
use hyper::header::{self, HeaderMap, HeaderName, HeaderValue};
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use percent_encoding::percent_decode_str;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::convert::Infallible;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::Ipv4Addr;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::unbounded_channel;
use tokio::sync::{watch, Mutex};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::handshake::server::create_response_with_body;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Role, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Error as WebSocketError, Message};
use tokio_tungstenite::WebSocketStream;
use url::Url;

const COOKIE: &str = "inkling_web";
const ASSETS: &str = "/library-assets/";
/// A 50 MB file (the capture limit) grows by a third as base64 inside a JSON frame.
const MAX_MESSAGE_BYTES: usize = 80 * 1024 * 1024;
const MAX_PAIR_BODY_BYTES: usize = 1024;
const PAIR_ATTEMPTS_PER_MINUTE: usize = 10;
const CHUNK_BYTES: usize = 256 * 1024;
/// How long a browser has to finish once it is told to go.
const LEAVE: Duration = Duration::from_secs(2);
const SIGNED_OUT: CloseCode = CloseCode::Library(4401);

type Body = UnsyncBoxBody<Bytes, io::Error>;

#[derive(Clone)]
struct Settings {
    enabled: bool,
    port: u16,
    token: String,
}

/// An open port. Dropped, it is closed, and so are its connections.
struct Listening {
    accepting: JoinHandle<()>,
    _open: watch::Sender<()>,
}

pub struct Host {
    settings_path: PathBuf,
    renderer: Option<PathBuf>,
    settings: RefCell<Settings>,
    listening: RefCell<Option<Listening>>,
    error: RefCell<Option<String>>,
    /// Held through one change at a time, so a toggle cannot race a reset.
    changing: Mutex<()>,
    is_started: Cell<bool>,
    signed_out: watch::Sender<()>,
    pair_attempts: RefCell<Vec<Instant>>,
}

fn new_token() -> io::Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(BASE64_URL_SAFE_NO_PAD.encode(bytes))
}

fn load_settings(path: &Path) -> Settings {
    match std::fs::read(path) {
        Ok(json) => {
            let saved = read_json(&json).unwrap_or_default();
            let port = saved["port"]
                .as_u64()
                .and_then(|port| u16::try_from(port).ok());
            let token = saved["token"].as_str().filter(|token| token.len() >= 32);
            if let (Some(enabled), Some(port), Some(token)) =
                (saved["enabled"].as_bool(), port, token)
            {
                return Settings {
                    enabled,
                    port,
                    token: token.to_string(),
                };
            }
            log::warn(
                "the web access settings are not valid, so it starts turned off",
                json!({}),
            );
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => log::failed(
            "the web access settings could not be read, so it starts turned off",
            &error,
        ),
    }
    Settings {
        enabled: false,
        port: 0,
        // Turning it on makes one; an empty token signs nobody in.
        token: String::new(),
    }
}

impl Host {
    pub fn new(library_directory: &Path, renderer: Option<PathBuf>) -> Self {
        let settings_path = library_directory.join("web-access.json");
        Host {
            settings: RefCell::new(load_settings(&settings_path)),
            settings_path,
            renderer,
            listening: RefCell::default(),
            error: RefCell::default(),
            changing: Mutex::new(()),
            is_started: Cell::default(),
            signed_out: watch::Sender::new(()),
            pair_attempts: RefCell::default(),
        }
    }

    fn save(&self, settings: Settings) -> Result<(), String> {
        let write = || {
            let temporary = self.settings_path.with_extension(format!(
                "{}.tmp",
                crate::writes::new_id().map_err(io::Error::other)?
            ));
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            let saved = json!({
                "enabled": settings.enabled, "port": settings.port, "token": settings.token,
            });
            let written = options
                .open(&temporary)
                .and_then(|mut file| file.write_all(saved.to_string().as_bytes()))
                .and_then(|()| std::fs::rename(&temporary, &self.settings_path));
            if written.is_err() {
                let _ = std::fs::remove_file(&temporary);
            }
            written
        };
        write().map_err(|error| format!("inkling could not save web access: {error}"))?;
        *self.settings.borrow_mut() = settings;
        Ok(())
    }

    fn status(&self) -> Value {
        let settings = self.settings.borrow();
        let url = (settings.enabled && self.listening.borrow().is_some()).then(|| {
            format!(
                "http://127.0.0.1:{}/#pair={}",
                settings.port, settings.token
            )
        });
        let error = self.error.borrow().clone().filter(|_| settings.enabled);
        json!({ "enabled": settings.enabled, "url": url, "error": error })
    }

    fn sign_out(&self) {
        self.signed_out.send_replace(());
    }

    fn is_token(&self, given: &str) -> bool {
        let expected = &self.settings.borrow().token;
        // Every byte is looked at, so the time taken says nothing of where they differ.
        !expected.is_empty()
            && given.len() == expected.len()
            && std::hint::black_box(
                given
                    .bytes()
                    .zip(expected.bytes())
                    .fold(0, |differing, (a, b)| differing | (a ^ b)),
            ) == 0
    }

    fn is_paired(&self, headers: &HeaderMap) -> bool {
        headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|cookies| cookies.to_str().ok())
            .flat_map(|cookies| cookies.split(';'))
            .filter_map(|cookie| cookie.split_once('='))
            .find(|(name, _)| name.trim() == COOKIE)
            .is_some_and(|(_, value)| self.is_token(value.trim()))
    }

    async fn stop(&self) {
        self.sign_out();
        let Some(Listening { accepting, _open }) = self.listening.take() else {
            return;
        };
        // The port is free once the task that held it is gone.
        accepting.abort();
        let _ = accepting.await;
        log::info("web access closed", json!({}));
    }
}

async fn start(library: &Rc<Library>) {
    let host = &library.web;
    let mut settings = host.settings.borrow().clone();
    let saved = settings.port;
    let bound = match TcpListener::bind((Ipv4Addr::LOCALHOST, saved)).await {
        // The saved port is taken: take any free one, and the link changes with it.
        Err(error) if error.kind() == io::ErrorKind::AddrInUse && saved != 0 => {
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await
        }
        bound => bound,
    };
    let opened = bound.and_then(|listener| Ok((listener.local_addr()?.port(), listener)));
    let opened = opened
        .map_err(|error| {
            log::error("web access could not open", &error);
            format!("inkling could not open web access: {error}")
        })
        .and_then(|(port, listener)| {
            if port != saved {
                settings.port = port;
                host.save(settings)?;
            }
            log::info(
                "web access opened",
                json!({ "port": port, "moved": (saved != 0 && port != saved).then_some(true) }),
            );
            Ok(listener)
        });
    let error = match opened {
        Ok(listener) => {
            let (open, _) = watch::channel(());
            let accepting =
                tokio::task::spawn_local(accept(listener, library.clone(), open.subscribe()));
            host.listening.replace(Some(Listening {
                accepting,
                _open: open,
            }));
            None
        }
        Err(error) => Some(error),
    };
    host.error.replace(error);
}

/// Starts it, if it was left on, before anything is said or changed about it.
async fn started(library: &Rc<Library>) {
    if !library.web.is_started.replace(true) && library.web.settings.borrow().enabled {
        start(library).await;
    }
}

pub async fn status(library: &Rc<Library>) -> Value {
    let _changing = library.web.changing.lock().await;
    started(library).await;
    library.web.status()
}

pub async fn set_enabled(library: &Rc<Library>, enabled: bool) -> Reply {
    let host = &library.web;
    let _changing = host.changing.lock().await;
    started(library).await;
    let mut settings = host.settings.borrow().clone();
    let is_open = host.listening.borrow().is_some();
    if enabled == settings.enabled && (!enabled || is_open) {
        return Ok(host.status());
    }
    settings.enabled = enabled;
    if settings.token.is_empty() {
        settings.token = new_token().map_err(|error| error.to_string())?;
    }
    host.save(settings)?;
    if enabled {
        start(library).await;
    } else {
        host.stop().await;
    }
    Ok(host.status())
}

/// A new link, which signs out every browser that used the old one.
pub async fn reset(library: &Rc<Library>) -> Reply {
    let host = &library.web;
    let _changing = host.changing.lock().await;
    started(library).await;
    let mut settings = host.settings.borrow().clone();
    settings.token = new_token().map_err(|error| error.to_string())?;
    host.save(settings)?;
    host.sign_out();
    Ok(host.status())
}

async fn accept(listener: TcpListener, library: Rc<Library>, open: watch::Receiver<()>) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                tokio::task::spawn_local(connection(stream, library.clone(), open.clone()));
            }
            Err(error) => {
                // Such as too many open files, which the next turn would only meet again.
                log::failed("web access could not take a connection", &error);
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
    }
}

async fn connection(stream: TcpStream, library: Rc<Library>, mut open: watch::Receiver<()>) {
    let answer = service_fn(|request| {
        let library = library.clone();
        async move { Ok::<_, Infallible>(handle(request, &library).await) }
    });
    let serving = hyper::server::conn::http1::Builder::new()
        .timer(TokioTimer::new())
        .serve_connection(TokioIo::new(stream), answer)
        .with_upgrades();
    let mut serving = std::pin::pin!(serving);
    tokio::select! {
        // However one ends, the browser is gone.
        _ = &mut serving => {}
        _ = open.changed() => {
            serving.as_mut().graceful_shutdown();
            let _ = tokio::time::timeout(LEAVE, serving).await;
        }
    }
}

fn empty() -> Body {
    Empty::new().map_err(|never| match never {}).boxed_unsync()
}

fn plain(status: StatusCode) -> Response<Body> {
    let mut response = Response::new(empty());
    *response.status_mut() = status;
    response
}

fn no_store(status: StatusCode) -> Response<Body> {
    let mut response = plain(status);
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// The first of what a header lists.
fn first<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    Some(headers.get(name)?.to_str().ok()?.split(',').next()?.trim())
}

/// True when the browser says the request comes from this host's own page. A page on another site
/// cannot forge `Origin`, and a proxy in front may rewrite `Host`, so the forwarded host counts
/// too.
fn is_same_origin(headers: &HeaderMap) -> bool {
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|origin| Url::parse(origin.to_str().ok()?).ok());
    let Some(origin) = origin else {
        return false;
    };
    let Some(mut host) = origin.host_str().map(str::to_string) else {
        return false;
    };
    if let Some(port) = origin.port() {
        host = format!("{host}:{port}");
    }
    ["host", "x-forwarded-host"]
        .iter()
        .any(|name| first(headers, name) == Some(host.as_str()))
}

async fn handle(mut request: Request<Incoming>, library: &Rc<Library>) -> Response<Body> {
    // As a browser reads it, with `..` taken out.
    let Some(path) = Url::parse("http://host")
        .and_then(|host| host.join(&request.uri().to_string()))
        .ok()
        .map(|url| url.path().to_string())
    else {
        return no_store(StatusCode::BAD_REQUEST);
    };
    let host = &library.web;
    if request.headers().contains_key(header::UPGRADE) {
        return connect(&mut request, &path, library);
    }
    if path == "/api/pair" && request.method() == Method::POST {
        return pair(request, host).await;
    }
    let is_paired = host.is_paired(request.headers());
    if path == "/api/session" {
        return no_store(if is_paired {
            StatusCode::NO_CONTENT
        } else {
            StatusCode::UNAUTHORIZED
        });
    }
    // Half an escape, or one that is not text.
    let broken = path
        .split('%')
        .skip(1)
        .any(|escape| !matches!(escape.as_bytes(), [a, b, ..] if a.is_ascii_hexdigit() && b.is_ascii_hexdigit()));
    let Some(mut path) = percent_decode_str(&path)
        .decode_utf8()
        .ok()
        .filter(|_| !broken)
        .map(|path| path.into_owned())
    else {
        return no_store(StatusCode::BAD_REQUEST);
    };
    let is_asset = path.starts_with(ASSETS);
    if is_asset && !is_paired {
        return no_store(StatusCode::UNAUTHORIZED);
    }
    if path.ends_with('/') {
        path += "index.html";
    }
    let (root, path) = match path.strip_prefix(ASSETS) {
        Some(asset) => (library.assets(), format!("/{asset}")),
        None => match &host.renderer {
            Some(renderer) => (renderer.clone(), path),
            None => return plain(StatusCode::NOT_FOUND),
        },
    };
    let (request, _) = request.into_parts();
    let file = tokio::task::spawn_blocking(move || {
        serve_file(&request.method, &request.headers, &root, &path)
    });
    let mut response = file
        .await
        .unwrap_or_else(|_| plain(StatusCode::INTERNAL_SERVER_ERROR));
    if response.status().is_success() {
        let headers = response.headers_mut();
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(CONTENT_SECURITY_POLICY),
        );
        headers.insert(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        );
        if is_asset {
            headers
                .entry(header::CACHE_CONTROL)
                .or_insert(HeaderValue::from_static("private, no-cache"));
        }
    }
    response
}

async fn pair(request: Request<Incoming>, host: &Host) -> Response<Body> {
    let refuse = |status: StatusCode, reason: &str| {
        log::warn(
            "a browser could not sign in",
            json!({ "status": status.as_u16(), "reason": reason }),
        );
        no_store(status)
    };
    if !is_same_origin(request.headers()) {
        return refuse(StatusCode::FORBIDDEN, "another site asked");
    }
    {
        let mut attempts = host.pair_attempts.borrow_mut();
        attempts.retain(|attempt| attempt.elapsed() < Duration::from_secs(60));
        if attempts.len() >= PAIR_ATTEMPTS_PER_MINUTE {
            return refuse(StatusCode::TOO_MANY_REQUESTS, "too many attempts");
        }
        attempts.push(Instant::now());
    }
    let is_secure = request
        .headers()
        .get("x-forwarded-proto")
        .is_some_and(|scheme| scheme == "https");
    let body = Limited::new(request.into_body(), MAX_PAIR_BODY_BYTES).collect();
    let given = tokio::time::timeout(Duration::from_secs(30), body)
        .await
        .ok()
        .and_then(Result::ok)
        .and_then(|body| read_json(&body.to_bytes()).ok());
    let is_current = given.is_some_and(|given| {
        given["token"]
            .as_str()
            .is_some_and(|token| host.is_token(token))
    });
    if !is_current {
        return refuse(StatusCode::UNAUTHORIZED, "the link is not the current one");
    }
    let cookie = format!(
        "{COOKIE}={}; HttpOnly; SameSite=Strict; Path=/; Max-Age=31536000{}",
        host.settings.borrow().token,
        if is_secure { "; Secure" } else { "" }
    );
    let Ok(cookie) = HeaderValue::from_str(&cookie) else {
        return refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "the saved token is damaged",
        );
    };
    log::info("a browser signed in", json!({}));
    let mut response = no_store(StatusCode::NO_CONTENT);
    response.headers_mut().insert(header::SET_COOKIE, cookie);
    response
}

fn connect(request: &mut Request<Incoming>, path: &str, library: &Rc<Library>) -> Response<Body> {
    let headers = request.headers();
    let is_paired = library.web.is_paired(headers);
    if path != "/rpc" || !is_same_origin(headers) || !is_paired {
        let reason = if is_paired {
            "another site asked"
        } else {
            "not signed in"
        };
        log::warn(
            "a browser connection was refused",
            json!({ "reason": reason }),
        );
        let mut response = plain(StatusCode::UNAUTHORIZED);
        let headers = response.headers_mut();
        headers.insert(header::CONNECTION, HeaderValue::from_static("close"));
        return response;
    }
    let Ok(response) = create_response_with_body(request, empty) else {
        return plain(StatusCode::BAD_REQUEST);
    };
    let upgraded = hyper::upgrade::on(request);
    // From before the cookie could stop counting, so signing out reaches this one too.
    let signed_out = library.web.signed_out.subscribe();
    let library = library.clone();
    tokio::task::spawn_local(async move {
        if let Ok(upgraded) = upgraded.await {
            let config = WebSocketConfig::default()
                .max_message_size(Some(MAX_MESSAGE_BYTES))
                .max_frame_size(Some(MAX_MESSAGE_BYTES));
            let stream = WebSocketStream::from_raw_socket(
                TokioIo::new(upgraded),
                Role::Server,
                Some(config),
            )
            .await;
            converse(stream, library, signed_out).await;
        }
    });
    response
}

/// One browser's calls, as Effect RPC's JSON: a message or an array of them in each frame.
async fn converse(
    stream: WebSocketStream<TokioIo<hyper::upgrade::Upgraded>>,
    library: Rc<Library>,
    mut signed_out: watch::Receiver<()>,
) {
    log::info("a browser connected", json!({}));
    let (mut output, mut input) = stream.split();
    let (sender, mut outgoing) = unbounded_channel::<Value>();
    let mut session = Session::new(library, sender.clone(), true);
    let close = {
        let read = async {
            while let Some(frame) = input.next().await {
                let json = match frame {
                    Ok(Message::Text(text)) => Bytes::from(text),
                    Ok(Message::Binary(bytes)) => bytes,
                    Ok(_) => continue,
                    Err(WebSocketError::Capacity(_)) => {
                        return Some((CloseCode::Size, "too large"));
                    }
                    Err(_) => return None,
                };
                match read_json(&json) {
                    Ok(Value::Array(messages)) => {
                        messages
                            .into_iter()
                            .for_each(|message| session.receive(message));
                    }
                    Ok(message) => session.receive(message),
                    Err(error) => {
                        let _ =
                            sender.send(json!({ "_tag": "Defect", "defect": error.to_string() }));
                    }
                }
            }
            None
        };
        let write = async {
            while let Some(response) = outgoing.recv().await {
                let sent = output.send(Message::text(response.to_string())).await;
                if sent.is_err() {
                    break;
                }
            }
            None
        };
        tokio::select! {
            ended = read => ended,
            ended = write => ended,
            _ = signed_out.changed() => Some((SIGNED_OUT, "signed out")),
        }
    };
    // It can neither ask nor hear anything more, however long it takes to hang up.
    drop(session);
    if let Some((code, reason)) = close {
        let _ = tokio::time::timeout(LEAVE, async {
            let reason = reason.into();
            let _ = output
                .send(Message::Close(Some(CloseFrame { code, reason })))
                .await;
            while let Some(Ok(_)) = input.next().await {}
        })
        .await;
    }
    log::info("a browser disconnected", json!({}));
}

/// `contentSecurityPolicy` in `packages/library/src/content-security-policy.ts`.
const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; base-uri 'self'; form-action 'self'; \
    frame-ancestors 'none'; object-src 'none'; script-src 'self'; \
    style-src 'self' 'unsafe-inline'; font-src 'self' data:; \
    img-src 'self' data: blob: https:; media-src 'self' data: blob: https:; \
    connect-src 'self' https: wss: ws://127.0.0.1:* ws://localhost:*; worker-src 'self' blob:; \
    frame-src https://www.youtube-nocookie.com https://player.vimeo.com https://www.loom.com \
    https://open.spotify.com https://w.soundcloud.com https://player.twitch.tv \
    https://platform.twitter.com";

/// `packages/library/src/app-content-types.ts`.
fn content_type(path: &Path) -> &'static str {
    let extension = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    match extension.as_str() {
        "avif" => "image/avif",
        "css" => "text/css; charset=utf-8",
        "gif" => "image/gif",
        "html" => "text/html; charset=utf-8",
        "ico" => "image/x-icon",
        "jpeg" | "jpg" => "image/jpeg",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "wasm" => "application/wasm",
        "webp" => "image/webp",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

enum Asked {
    Whole,
    Part(RangeInclusive<u64>),
    Unsatisfiable,
}

/// Several ranges, other units and malformed ones are ignored: RFC 9110 lets a server answer
/// those with the whole file, and a multipart body is not worth it for local media.
fn read_range(header: &str, size: u64) -> Asked {
    let header = header.trim();
    let Some((first, last)) = header
        .get(..6)
        .filter(|unit| unit.eq_ignore_ascii_case("bytes="))
        .and_then(|_| header[6..].split_once('-'))
    else {
        return Asked::Whole;
    };
    let is_number = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if !is_number(first) || !is_number(last) || (first.is_empty() && last.is_empty()) {
        return Asked::Whole;
    }
    // One too long to count is past any file's end.
    let number = |text: &str| text.parse().unwrap_or(u64::MAX);
    if first.is_empty() {
        let length: u64 = number(last);
        if length == 0 || size == 0 {
            return Asked::Unsatisfiable;
        }
        return Asked::Part(size.saturating_sub(length)..=size - 1);
    }
    let start = number(first);
    if !last.is_empty() && number(last) < start {
        return Asked::Whole;
    }
    if start >= size {
        return Asked::Unsatisfiable;
    }
    let end = if last.is_empty() {
        u64::MAX
    } else {
        number(last)
    };
    Asked::Part(start..=end.min(size - 1))
}

/// Serves a file under `root` without reading it into memory, so a large video or PDF starts
/// playing before it is loaded and seeks through ranges: `serveAssetFile` in
/// `packages/library/src/asset-response.ts`.
fn serve_file(method: &Method, headers: &HeaderMap, root: &Path, path: &str) -> Response<Body> {
    if method != Method::GET && method != Method::HEAD {
        let mut response = plain(StatusCode::METHOD_NOT_ALLOWED);
        let headers = response.headers_mut();
        headers.insert(header::ALLOW, HeaderValue::from_static("GET, HEAD"));
        return response;
    }
    // With the dot in front, a path that is absolute stays one under the root.
    let inside = resolve(&root.join(format!(".{path}")))
        .and_then(|file| Ok(file.starts_with(resolve(root)?)));
    if !matches!(inside, Ok(true)) {
        return plain(StatusCode::FORBIDDEN);
    }
    read_file(method, headers, root, path).unwrap_or_else(|_| plain(StatusCode::NOT_FOUND))
}

fn read_file(
    method: &Method,
    headers: &HeaderMap,
    root: &Path,
    path: &str,
) -> io::Result<Response<Body>> {
    let real = std::fs::canonicalize(root.join(format!(".{path}")))?;
    let found = std::fs::metadata(&real)?;
    if !found.is_file() || !real.starts_with(std::fs::canonicalize(root)?) {
        return Ok(plain(StatusCode::FORBIDDEN));
    }
    let mut file = File::open(&real)?;
    let size = found.len();
    let modified = found.modified()?;
    let millis = modified
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    // Asset URLs are not versioned (thumbnail.webp is rewritten in place), so these are
    // validators only and no response may be marked immutable.
    let etag = format!("\"{millis:x}-{size:x}\"");
    let last_modified = httpdate::fmt_http_date(modified);

    let given = |name| {
        headers
            .get(name)
            .and_then(|value: &HeaderValue| value.to_str().ok())
    };
    // A stale If-Range means the file changed since the client's earlier bytes: send it all.
    let is_current =
        given(header::IF_RANGE).is_none_or(|seen| seen == etag || seen == last_modified);
    let asked = match given(header::RANGE) {
        Some(range) if is_current => read_range(range, size),
        _ => Asked::Whole,
    };
    let mut set: Vec<(HeaderName, String)> = vec![(header::ACCEPT_RANGES, "bytes".into())];
    let (status, start, length) = match asked {
        Asked::Whole => (StatusCode::OK, 0, size),
        Asked::Part(part) => {
            let (start, end) = part.into_inner();
            set.push((header::CONTENT_RANGE, format!("bytes {start}-{end}/{size}")));
            (StatusCode::PARTIAL_CONTENT, start, end - start + 1)
        }
        Asked::Unsatisfiable => {
            set.push((header::CONTENT_RANGE, format!("bytes */{size}")));
            (StatusCode::RANGE_NOT_SATISFIABLE, 0, 0)
        }
    };
    let mut response = plain(status);
    if status.is_success() {
        set.extend([
            (header::CONTENT_LENGTH, length.to_string()),
            (header::CONTENT_TYPE, content_type(&real).into()),
            (header::ETAG, etag),
            (header::LAST_MODIFIED, last_modified),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".into()),
        ]);
        if real.to_string_lossy().ends_with("thumbnail.webp") {
            set.push((header::CACHE_CONTROL, "no-cache".into()));
        }
        if method == Method::GET && length > 0 {
            file.seek(SeekFrom::Start(start))?;
            *response.body_mut() = file_body(file, length);
        }
    }
    for (name, value) in set {
        let value = HeaderValue::try_from(value).map_err(io::Error::other)?;
        response.headers_mut().insert(name, value);
    }
    Ok(response)
}

fn file_body(file: File, length: u64) -> Body {
    let chunks = stream::try_unfold((file, length), |(mut file, left)| async move {
        if left == 0 {
            return Ok(None);
        }
        let read = tokio::task::spawn_blocking(move || {
            let mut chunk = vec![0; CHUNK_BYTES.min(usize::try_from(left).unwrap_or(CHUNK_BYTES))];
            let count = file.read(&mut chunk)?;
            if count == 0 {
                // It got shorter, and the answer already said how long it is.
                return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
            }
            chunk.truncate(count);
            Ok((chunk, file))
        });
        let (chunk, file) = read.await.map_err(io::Error::other)??;
        let left = left - chunk.len() as u64;
        Ok(Some((Frame::data(Bytes::from(chunk)), (file, left))))
    });
    StreamBody::new(chunks).boxed_unsync()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_hosts_own_page_counts_as_the_same_origin() {
        let same = |given: &[(&'static str, &str)]| {
            let headers = given
                .iter()
                .map(|(name, value)| {
                    let value = HeaderValue::from_str(value).unwrap();
                    (HeaderName::from_static(name), value)
                })
                .collect();
            is_same_origin(&headers)
        };
        let host = ("host", "127.0.0.1:5000");
        assert!(same(&[("origin", "http://127.0.0.1:5000"), host]));
        let forwarded = ("x-forwarded-host", "desk.example.net, other");
        assert!(same(&[
            ("origin", "https://desk.example.net"),
            host,
            forwarded
        ]));
        assert!(!same(&[("origin", "https://evil.example"), host]));
        assert!(!same(&[("origin", "null"), host]));
        assert!(!same(&[("origin", "file://"), ("host", "")]));
        assert!(!same(&[host]));
    }
}
