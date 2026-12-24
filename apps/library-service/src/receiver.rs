//! The port on this computer that the browser extension saves to:
//! `apps/desktop/src/capture/server.ts`. It answers only extension origins that hold the pairing
//! token. Local programs holding the token can also drive the app's window through it.

use crate::app::App;
use crate::capture::{self, MAX_JSON_BYTES};
use crate::database::Library;
use crate::http::{self, full, is_same_secret, text, Body, Limiter, Listening};
use crate::log;
use crate::rpc::Failure;
use crate::text::trim;
use crate::writes::{new_id, now};
use base64::prelude::{Engine, BASE64_STANDARD};
use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper::header::{self, HeaderMap, HeaderName, HeaderValue};
use hyper::{Method, Request, Response, StatusCode};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::io::{self, Write};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{oneshot, Mutex};

/// `captureReceiverPorts` in `packages/contracts/src/capture.ts`, then any that is free: the
/// app's own check still works there, and the extension, which cannot find it, saves through the
/// capture link.
const PORTS: [u16; 4] = [17872, 27872, 37872, 0];
const REQUESTS_PER_MINUTE: usize = 60;
const READ: Duration = Duration::from_secs(10);
/// What a save in progress gets when the service stops: an image can take 30 seconds.
const FINISH: Duration = Duration::from_secs(25);
const HEALTH: &str = "/v1/health";
const CAPTURES: &str = "/v1/captures";
const PAIR: &str = "/v1/pair";
const COMMANDS: &str = "/v1/commands";
const STATE: &str = "/v1/state";
const SCREENSHOT: &str = "/v1/screenshot";
const FAILURES: &str = "/v1/extension-failures";
/// What a request asked for, as the log names it: an unknown path could hold anything.
const KNOWN: [&str; 6] = [CAPTURES, PAIR, COMMANDS, STATE, SCREENSHOT, FAILURES];
const MOST_FAILURES: usize = 20;
/// `extensionFailureReasons` in `packages/contracts/src/capture.ts`.
const FAILURE_REASONS: [&str; 5] = [
    "refused",
    "rejected",
    "lost",
    "not-connected",
    "link-failed",
];

pub struct Receiver {
    token_path: PathBuf,
    token: RefCell<String>,
    listening: RefCell<Option<Listening>>,
    /// Held while it starts, since the app asks as soon as it connects.
    starting: Mutex<()>,
    limiter: RefCell<Limiter>,
    pairing: RefCell<Option<Pairing>>,
}

fn random_hex(length: usize) -> io::Result<String> {
    let mut bytes = vec![0; length];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn save_token(path: &Path, token: &str) -> io::Result<()> {
    let temporary = path.with_extension(format!("{}.tmp", new_id().map_err(io::Error::other)?));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let saved = options
        .open(&temporary)
        .and_then(|mut file| file.write_all(token.as_bytes()))
        .and_then(|()| std::fs::rename(&temporary, path));
    if saved.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    saved
}

impl Receiver {
    pub fn new(library_directory: &Path) -> Self {
        Receiver {
            token_path: library_directory.join("pairing_token"),
            token: RefCell::default(),
            listening: RefCell::default(),
            starting: Mutex::new(()),
            limiter: RefCell::new(Limiter::new(REQUESTS_PER_MINUTE)),
            pairing: RefCell::default(),
        }
    }

    /// The saved token, or a new one. One that cannot be saved still works until the service stops.
    fn load_token(&self) -> io::Result<()> {
        let stored = std::fs::read_to_string(&self.token_path).unwrap_or_default();
        let stored = trim(&stored);
        let is_valid = (32..=128).contains(&stored.len())
            && stored.bytes().all(|byte| byte.is_ascii_alphanumeric());
        let token = if is_valid {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::Permissions::from_mode(0o600);
                let _ = std::fs::set_permissions(&self.token_path, mode);
            }
            stored.to_string()
        } else {
            let token = random_hex(32)?;
            let _ = save_token(&self.token_path, &token);
            token
        };
        self.token.replace(token);
        Ok(())
    }

    pub async fn close(&self) {
        let _starting = self.starting.lock().await;
        if let Some(pairing) = self.pairing.take() {
            pairing.cancel();
        }
        if let Some(listening) = self.listening.take() {
            listening.close(FINISH).await;
        }
    }
}

pub async fn start(library: &Rc<Library>) {
    let receiver = &library.receiver;
    let _starting = receiver.starting.lock().await;
    let opened = async {
        receiver.load_token()?;
        let mut last = io::Error::other("no loopback port is free");
        for port in PORTS {
            match TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await {
                Ok(listener) => {
                    let library = library.clone();
                    let port = listener.local_addr()?.port();
                    return http::listen(listener, move |request| {
                        handle(request, library.clone(), port)
                    });
                }
                Err(error) => last = error,
            }
        }
        Err(last)
    };
    match opened.await {
        Ok(listening) => {
            http::opened(
                "the browser extension receiver started",
                listening.port,
                false,
            );
            receiver.listening.replace(Some(listening));
        }
        Err(error) => log::error("the browser extension receiver did not start", &error),
    }
}

fn port(receiver: &Receiver) -> Option<u16> {
    Some(receiver.listening.borrow().as_ref()?.port)
}

pub async fn status(library: &Rc<Library>) -> Value {
    let _starting = library.receiver.starting.lock().await;
    let port = port(&library.receiver);
    json!({ "running": port.is_some(), "port": port })
}

pub async fn regenerate(library: &Rc<Library>) -> Result<(), String> {
    let receiver = &library.receiver;
    let _starting = receiver.starting.lock().await;
    if receiver.listening.borrow().is_none() {
        return Err("The browser extension receiver is not running.".into());
    }
    let token = random_hex(32).map_err(|error| error.to_string())?;
    save_token(&receiver.token_path, &token).map_err(|error| error.to_string())?;
    receiver.token.replace(token);
    Ok(())
}

/// Asks it over the network, as the extension does.
pub async fn is_answering(library: &Rc<Library>) -> bool {
    let Some(port) = port(&library.receiver) else {
        return false;
    };
    let request = format!(
        "GET {HEALTH} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\n\r\n",
        library.receiver.token.borrow()
    );
    let ask = async {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
        stream.write_all(request.as_bytes()).await?;
        let mut status = [0; 12];
        stream.read_exact(&mut status).await?;
        Ok::<_, io::Error>(status == *b"HTTP/1.1 200")
    };
    matches!(tokio::time::timeout(READ, ask).await, Ok(Ok(true)))
}

#[derive(Clone, Copy, PartialEq)]
enum Answer {
    Pending,
    Approved,
    Denied,
}

/// The extension's request to be handed the pairing token.
struct Pairing {
    id: String,
    answer: Rc<Cell<Answer>>,
    /// Dropped to call the question off.
    asking: Option<oneshot::Sender<()>>,
}

impl Pairing {
    fn cancel(self) {
        if self.answer.get() == Answer::Pending {
            self.answer.set(Answer::Denied);
        }
    }

    /// Asks the user, with the app brought forward: the request arrives while they are in the
    /// browser.
    fn ask(app: Rc<App>) -> io::Result<Self> {
        let id = random_hex(16)?;
        let answer = Rc::new(Cell::new(Answer::Pending));
        let (asking, called_off) = oneshot::channel::<()>();
        let given = answer.clone();
        tokio::task::spawn_local(async move {
            let ask = async {
                app.open().await?;
                app.call("approvePairing", Value::Null).await
            };
            tokio::select! {
                approved = ask => {
                    if given.get() == Answer::Pending {
                        let is_approved = approved == Ok(json!(true));
                        given.set(if is_approved { Answer::Approved } else { Answer::Denied });
                    }
                }
                _ = called_off => {
                    given.set(Answer::Denied);
                    let _ = app.call("cancelPairing", Value::Null).await;
                }
            }
        });
        Ok(Pairing {
            id,
            answer,
            asking: Some(asking),
        })
    }
}

/// One request waits at a time: a second while the user is deciding cancels both, so another
/// extension cannot slip its own under the user's click.
fn start_pairing(library: &Library) -> Option<String> {
    let mut pairing = library.receiver.pairing.borrow_mut();
    if let Some(current) = pairing
        .as_mut()
        .filter(|current| current.answer.get() == Answer::Pending)
    {
        current.answer.set(Answer::Denied);
        current.asking.take();
        return None;
    }
    let asked = Pairing::ask(library.app.clone()).ok()?;
    let id = asked.id.clone();
    *pairing = Some(asked);
    Some(id)
}

/// The answer is read once: an approval hands the token over a single time.
fn read_pairing(receiver: &Receiver, id: &str) -> Option<Answer> {
    let mut pairing = receiver.pairing.borrow_mut();
    let answer = pairing
        .as_ref()
        .filter(|current| current.id == id)?
        .answer
        .get();
    if answer != Answer::Pending {
        *pairing = None;
    }
    Some(answer)
}

/// A browser extension's own origin. Pairing takes nothing else: a web page can send `null`.
fn is_extension(origin: &str) -> bool {
    ["chrome-extension", "moz-extension", "safari-web-extension"]
        .iter()
        .filter_map(|scheme| origin.strip_prefix(scheme)?.strip_prefix("://"))
        .any(|host| {
            !host.is_empty()
                && host
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
        })
}

fn is_allowed(origin: &str) -> bool {
    matches!(origin, "" | "null" | "app://local")
        || origin.starts_with("inkling://")
        || is_extension(origin)
}

/// An answer, with what lets the extension that asked read it.
struct Answers<'a> {
    origin: &'a str,
    is_shared: bool,
}

impl Answers<'_> {
    fn send(&self, status: u16, value: &Value) -> Response<Body> {
        let body = if value.is_null() {
            String::new()
        } else {
            value.to_string()
        };
        self.send_as(status, "application/json", body)
    }

    fn send_as(
        &self,
        status: u16,
        content_type: &'static str,
        body: impl Into<hyper::body::Bytes>,
    ) -> Response<Body> {
        let mut response = Response::new(full(body));
        *response.status_mut() = StatusCode::from_u16(status).unwrap_or_default();
        let headers = response.headers_mut();
        let mut set = |name: HeaderName, value: &'static str| {
            headers.insert(name, HeaderValue::from_static(value));
        };
        set(header::CONTENT_TYPE, content_type);
        set(header::CONNECTION, "close");
        if status == 429 {
            set(header::RETRY_AFTER, "60");
        }
        if self.is_shared {
            set(header::VARY, "Origin");
            let is_named = !matches!(self.origin, "" | "null") && is_allowed(self.origin);
            if let Some(origin) = HeaderValue::from_str(self.origin).ok().filter(|_| is_named) {
                headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
            }
        }
        response
    }

    fn refuse(&self, status: u16, error: &str) -> Response<Body> {
        self.send(status, &json!({ "error": error }))
    }
}

async fn handle(request: Request<Incoming>, library: Rc<Library>, port: u16) -> Response<Body> {
    let path = request.uri().path().to_string();
    let (request, body) = request.into_parts();
    let origin = request
        .headers
        .get(header::ORIGIN)
        .map(|origin| trim(&String::from_utf8_lossy(origin.as_bytes())).to_string());
    let response = answer(
        &request.method,
        &path,
        &request.headers,
        origin.as_deref(),
        body,
        &library,
        port,
    )
    .await;
    let status = response.status().as_u16();
    // Another inkling's extension asks here too, so a health check that is refused says nothing.
    if status >= 400 && path != HEALTH {
        log::warn(
            "a request to the capture receiver was refused",
            json!({
                "request": KNOWN.iter().find(|known| path.starts_with(*known)),
                "status": status,
            }),
        );
    }
    response
}

async fn answer(
    method: &Method,
    path: &str,
    headers: &HeaderMap,
    origin: Option<&str>,
    body: Incoming,
    library: &Rc<Library>,
    port: u16,
) -> Response<Body> {
    let receiver = &library.receiver;
    let shared = Answers {
        origin: origin.unwrap_or_default(),
        is_shared: true,
    };
    let own = Answers {
        origin: "",
        is_shared: false,
    };
    // A page that rebinds its own domain to this computer still sends that domain as the Host.
    if text(headers, header::HOST) != Some(format!("127.0.0.1:{port}").as_str()) {
        return own.refuse(403, "host-not-allowed");
    }
    if method == Method::OPTIONS {
        let mut response = shared.send(204, &Value::Null);
        for (name, value) in [
            (header::ACCESS_CONTROL_ALLOW_METHODS, "GET, POST, OPTIONS"),
            (
                header::ACCESS_CONTROL_ALLOW_HEADERS,
                "Authorization, Content-Type",
            ),
            (header::ACCESS_CONTROL_MAX_AGE, "600"),
        ] {
            let headers = response.headers_mut();
            headers.insert(name, HeaderValue::from_static(value));
        }
        return response;
    }
    if !is_allowed(shared.origin) {
        return shared.refuse(403, "origin-not-allowed");
    }
    let is_limited = || !receiver.limiter.borrow_mut().allows();
    // Pairing is how the extension gets the token, so it cannot ask for one. The user's approval
    // in the app is its gate, and the request id is the secret that reads the answer.
    if let Some(id) = path
        .strip_prefix(PAIR)
        .filter(|rest| rest.is_empty() || rest.starts_with('/'))
    {
        if method == Method::POST && id.is_empty() {
            if !is_extension(shared.origin) {
                return shared.refuse(403, "origin-not-allowed");
            }
            if is_limited() {
                return shared.refuse(429, "rate-limited");
            }
            return match start_pairing(library) {
                Some(id) => shared.send(202, &json!({ "app": "inkling", "id": id })),
                None => shared.refuse(409, "pairing-cancelled"),
            };
        }
        // Not rate-limited: the extension asks every second for as long as the user takes.
        let read = (method == Method::GET)
            .then(|| read_pairing(receiver, id.trim_start_matches('/')))
            .flatten();
        let status = match read {
            None => return shared.refuse(404, "not-found"),
            Some(Answer::Approved) => {
                let token = &*receiver.token.borrow();
                return shared.send(200, &json!({ "status": "approved", "token": token }));
            }
            Some(Answer::Pending) => "pending",
            Some(Answer::Denied) => "denied",
        };
        return shared.send(200, &json!({ "status": status }));
    }
    let is_paired = text(headers, header::AUTHORIZATION)
        .and_then(|given| given.strip_prefix("Bearer "))
        .is_some_and(|given| is_same_secret(given, &receiver.token.borrow()));
    if !is_paired {
        return shared.refuse(401, "unauthorized");
    }
    if [COMMANDS, STATE, SCREENSHOT].contains(&path) {
        // The extension's token lets it save, not drive the window: only local programs, which
        // send no Origin, drive it. Not rate-limited: a driver asks after every step.
        if origin.is_some() {
            return shared.refuse(403, "origin-not-allowed");
        }
        return drive(method, path, headers, body, &library.app, &own).await;
    }
    if is_limited() {
        return shared.refuse(429, "rate-limited");
    }
    if method == Method::GET && path == HEALTH {
        return shared.send(200, &json!({ "status": "ok" }));
    }
    if method != Method::POST || ![CAPTURES, FAILURES].contains(&path) {
        return shared.refuse(404, "not-found");
    }
    let body = match read_body(headers, body, &shared).await {
        Ok(body) => body,
        Err(refused) => return refused,
    };
    // Strictly, unlike the library's own calls: half a character here is a broken sender.
    let given: Value = serde_json::from_slice(body.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&body))
        .unwrap_or_default();
    if path == FAILURES {
        let is_taken = log_failures(&given);
        return shared.send(if is_taken { 204 } else { 422 }, &Value::Null);
    }
    let capture = match capture::read(&given) {
        Ok(capture) => capture,
        Err(message) => {
            let refused = json!({ "error": "invalid-capture", "message": message });
            return shared.send(422, &refused);
        }
    };
    match capture::save(library, &capture, "browser extension").await {
        Ok(saved) => {
            if saved.is_existing {
                library.app.show(&saved.id);
            }
            shared.send(201, &json!({ "id": saved.id }))
        }
        Err(Failure { message, .. }) => {
            log::error("the browser extension could not save", &*message);
            shared.refuse(503, "storage-unavailable")
        }
    }
}

async fn read_body(
    headers: &HeaderMap,
    body: Incoming,
    answers: &Answers<'_>,
) -> Result<hyper::body::Bytes, Response<Body>> {
    let content_type = text(headers, header::CONTENT_TYPE)
        .and_then(|given| given.split(';').next())
        .unwrap_or_default();
    if !trim(content_type).eq_ignore_ascii_case("application/json") {
        return Err(answers.refuse(415, "json-only"));
    }
    let length = text(headers, header::CONTENT_LENGTH).and_then(|length| length.parse().ok());
    if !length.is_some_and(|length: usize| (1..=MAX_JSON_BYTES).contains(&length)) {
        return Err(answers.refuse(413, "body-too-large"));
    }
    match tokio::time::timeout(READ, body.collect()).await {
        Ok(Ok(body)) => Ok(body.to_bytes()),
        _ => Err(answers.refuse(400, "bad-request")),
    }
}

/// Takes the extension's failed saves into the log. Each is a reason from a fixed list, a status
/// and a time; anything else in the request is dropped.
fn log_failures(given: &Value) -> bool {
    let Some(failures) = given["failures"].as_array() else {
        return false;
    };
    let whole = |value: &Value| {
        value
            .as_f64()
            .filter(|number| number.fract() == 0.0 && number.abs() < 9_007_199_254_740_992.0)
    };
    for failure in failures.iter().take(MOST_FAILURES) {
        let reason = failure["reason"]
            .as_str()
            .and_then(|reason| FAILURE_REASONS.iter().find(|known| **known == reason));
        if let (Some(reason), Some(at)) = (reason, whole(&failure["at"])) {
            log::warn(
                "the browser extension had a problem saving",
                json!({
                    "reason": reason,
                    "status": whole(&failure["status"]).map(|status| status as i64),
                    "secondsAgo": ((now() as f64 - at) / 1_000.0).round().max(0.0) as i64,
                }),
            );
        }
    }
    true
}

async fn drive(
    method: &Method,
    path: &str,
    headers: &HeaderMap,
    body: Incoming,
    app: &Rc<App>,
    answers: &Answers<'_>,
) -> Response<Body> {
    let answer = match path {
        COMMANDS if method == Method::POST => {
            let body = match read_body(headers, body, answers).await {
                Ok(body) => body,
                Err(refused) => return refused,
            };
            let action: Value = serde_json::from_slice(&body).unwrap_or_default();
            if !action.is_object() {
                return answers.refuse(422, "unknown-command");
            }
            let command = action["command"].clone();
            // The app knows every command, so it is the one to say that this is none.
            match app.call("runAction", action).await {
                Ok(Value::Null) => return answers.refuse(422, "unknown-command"),
                // Accepted, not done: the window still declines commands on the welcome screen or
                // under a dialog.
                Ok(Value::Bool(true)) => Some(answers.send(202, &json!({ "command": command }))),
                _ => None,
            }
        }
        STATE if method == Method::GET => app
            .call("windowState", Value::Null)
            .await
            .ok()
            .filter(|state| !state.is_null())
            .map(|state| answers.send(200, &state)),
        SCREENSHOT if method == Method::GET => app
            .call("windowScreenshot", Value::Null)
            .await
            .ok()
            .and_then(|png| BASE64_STANDARD.decode(png.as_str()?).ok())
            .map(|png| answers.send_as(200, "image/png", png)),
        _ => return answers.refuse(404, "not-found"),
    };
    answer.unwrap_or_else(|| answers.refuse(409, "no-window"))
}
