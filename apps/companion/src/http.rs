use crate::capture::validate_capture_payload;
use crate::gate::{
    bearer_token, cors_headers, host_allowed, origin_allowed, token_file_looks_valid, tokens_equal,
    RateLimiter,
};
use crate::inbox::InboxWriter;
use crate::launcher::InklingLauncher;
use crate::log;
use crate::{MAX_HEAD_BYTES, MAX_JSON_BYTES, READ_TIMEOUT_MS};
use serde_json::json;
use std::fmt;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub struct ServerConfig {
    pub library_directory: PathBuf,
    pub launcher: Arc<dyn InklingLauncher>,
    pub wake: bool,
    pub port: u16,
    pub quit: Arc<dyn Fn() + Send + Sync>,
}

pub struct CompanionServer {
    port: u16,
    shutdown: Arc<AtomicBool>,
    accept_thread: Option<JoinHandle<()>>,
}

impl CompanionServer {
    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn stop(&mut self) {
        if let Some(thread) = self.accept_thread.take() {
            self.shutdown.store(true, Ordering::SeqCst);
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

impl Drop for CompanionServer {
    fn drop(&mut self) {
        self.stop();
    }
}

struct ServerState {
    library_directory: PathBuf,
    port: u16,
    inbox: InboxWriter,
    launcher: Arc<dyn InklingLauncher>,
    wake: bool,
    quit: Arc<dyn Fn() + Send + Sync>,
    rate_limiter: RateLimiter,
}

pub fn start(config: ServerConfig) -> io::Result<CompanionServer> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, config.port))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let inbox = InboxWriter::new(&config.library_directory)?;
    let shutdown = Arc::new(AtomicBool::new(false));
    let state = Arc::new(ServerState {
        library_directory: config.library_directory,
        port,
        inbox,
        launcher: config.launcher,
        wake: config.wake,
        quit: config.quit,
        rate_limiter: RateLimiter::new(),
    });
    let accept_shutdown = Arc::clone(&shutdown);
    let accept_thread = thread::spawn(move || accept_loop(listener, state, accept_shutdown));
    Ok(CompanionServer {
        port,
        shutdown,
        accept_thread: Some(accept_thread),
    })
}

fn accept_loop(listener: TcpListener, state: Arc<ServerState>, shutdown: Arc<AtomicBool>) {
    let mut workers = Vec::new();
    loop {
        if shutdown.load(Ordering::SeqCst) {
            break;
        }
        match listener.accept() {
            Ok((stream, _)) => {
                if shutdown.load(Ordering::SeqCst) {
                    drop(stream);
                    break;
                }
                workers.retain(JoinHandle::is_finished);
                let worker_state = Arc::clone(&state);
                if let Ok(worker) = thread::Builder::new().spawn(move || {
                    let _ = handle_connection(stream, worker_state);
                }) {
                    workers.push(worker);
                }
            }
            Err(_) if shutdown.load(Ordering::SeqCst) => break,
            Err(_) => thread::park_timeout(Duration::from_millis(10)),
        }
    }
}

fn handle_connection(mut stream: TcpStream, state: Arc<ServerState>) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_millis(READ_TIMEOUT_MS)))?;
    stream.set_write_timeout(Some(Duration::from_millis(READ_TIMEOUT_MS)))?;
    stream.set_nodelay(true)?;
    let outcome = {
        let mut reader = BufReader::new(&mut stream);
        match read_request_head(&mut reader) {
            Ok(request) => handle_request(&request, &state, &mut reader),
            Err(RequestError::Timeout) | Err(RequestError::UnexpectedEnd) => None,
            Err(error) => Some(RequestOutcome::response(error_response(&error, Vec::new()))),
        }
    };
    let Some(outcome) = outcome else {
        return Ok(());
    };
    write_outcome(&mut stream, &outcome, state.quit.as_ref())
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RequestError {
    BadRequest,
    HeadersTooLarge,
    BodyTooLarge,
    Timeout,
    UnexpectedEnd,
}

impl fmt::Display for RequestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::BadRequest => "bad request",
            Self::HeadersTooLarge => "request headers are too large",
            Self::BodyTooLarge => "request body is too large",
            Self::Timeout => "request timed out",
            Self::UnexpectedEnd => "request ended before it was complete",
        };
        formatter.write_str(message)
    }
}

struct RequestHead {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    deadline: Instant,
}

fn io_request_error(error: io::Error) -> RequestError {
    match error.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => RequestError::Timeout,
        io::ErrorKind::UnexpectedEof => RequestError::UnexpectedEnd,
        _ => RequestError::BadRequest,
    }
}

fn ensure_deadline(deadline: Instant) -> Result<(), RequestError> {
    if Instant::now() >= deadline {
        Err(RequestError::Timeout)
    } else {
        Ok(())
    }
}

fn read_exact_deadline(
    reader: &mut impl BufRead,
    buffer: &mut [u8],
    deadline: Instant,
) -> Result<(), RequestError> {
    let mut filled = 0;
    while filled < buffer.len() {
        ensure_deadline(deadline)?;
        let read = reader
            .read(&mut buffer[filled..])
            .map_err(io_request_error)?;
        if read == 0 {
            return Err(RequestError::UnexpectedEnd);
        }
        filled += read;
        ensure_deadline(deadline)?;
    }
    Ok(())
}

fn read_limited_line(
    reader: &mut impl BufRead,
    count: &mut usize,
    limit: usize,
    deadline: Instant,
) -> Result<Option<Vec<u8>>, RequestError> {
    let mut line = Vec::new();
    loop {
        ensure_deadline(deadline)?;
        let mut byte = [0u8];
        let read = reader.read(&mut byte).map_err(io_request_error)?;
        ensure_deadline(deadline)?;
        if read == 0 {
            if line.is_empty() {
                return Ok(None);
            }
            return Err(RequestError::UnexpectedEnd);
        }
        *count += 1;
        if *count > limit {
            return Err(RequestError::HeadersTooLarge);
        }
        if byte[0] == b'\n' {
            if line.pop() != Some(b'\r') {
                return Err(RequestError::BadRequest);
            }
            return Ok(Some(line));
        }
        line.push(byte[0]);
    }
}

fn read_request_head(reader: &mut impl BufRead) -> Result<RequestHead, RequestError> {
    let deadline = Instant::now() + Duration::from_millis(READ_TIMEOUT_MS);
    let mut head_bytes = 0usize;
    let Some(request_line) = read_limited_line(reader, &mut head_bytes, MAX_HEAD_BYTES, deadline)?
    else {
        return Err(RequestError::UnexpectedEnd);
    };
    let request_line = String::from_utf8(request_line).map_err(|_| RequestError::BadRequest)?;
    let parts = request_line.split(' ').collect::<Vec<_>>();
    if parts.len() != 3 || parts[2] != "HTTP/1.1" || !valid_method(parts[0]) {
        return Err(RequestError::BadRequest);
    }
    if parts[1].is_empty() || parts[1].chars().any(|char| char.is_control()) {
        return Err(RequestError::BadRequest);
    }

    let mut headers = Vec::new();
    loop {
        let Some(line) = read_limited_line(reader, &mut head_bytes, MAX_HEAD_BYTES, deadline)?
        else {
            return Err(RequestError::UnexpectedEnd);
        };
        if line.is_empty() {
            break;
        }
        let line = String::from_utf8(line).map_err(|_| RequestError::BadRequest)?;
        if line.starts_with([' ', '\t']) {
            return Err(RequestError::BadRequest);
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(RequestError::BadRequest);
        };
        if !valid_header_name(name)
            || value
                .chars()
                .any(|char| char != '\t' && char.is_control() && char != '\r' && char != '\n')
        {
            return Err(RequestError::BadRequest);
        }
        headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
    }

    Ok(RequestHead {
        method: parts[0].to_string(),
        target: parts[1].to_string(),
        headers,
        deadline,
    })
}

fn valid_method(method: &str) -> bool {
    !method.is_empty()
        && method
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'-')
}

fn valid_header_name(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|byte| {
            byte.is_ascii_alphanumeric()
                || matches!(
                    byte,
                    b'!' | b'#'
                        | b'$'
                        | b'%'
                        | b'&'
                        | b'\''
                        | b'*'
                        | b'+'
                        | b'-'
                        | b'.'
                        | b'^'
                        | b'_'
                        | b'`'
                        | b'|'
                        | b'~'
                )
        })
}

fn header<'a>(request: &'a RequestHead, name: &str) -> Option<&'a str> {
    request
        .headers
        .iter()
        .find(|(header, _)| header == name)
        .map(|(_, value)| value.as_str())
}

fn duplicate_header(request: &RequestHead, name: &str) -> bool {
    request
        .headers
        .iter()
        .filter(|(header, _)| header == name)
        .count()
        > 1
}

fn read_body(
    reader: &mut impl BufRead,
    headers: &[(String, String)],
    deadline: Instant,
) -> Result<Vec<u8>, RequestError> {
    if headers
        .iter()
        .filter(|(name, _)| name == "content-length")
        .count()
        > 1
    {
        return Err(RequestError::BadRequest);
    }
    if headers.iter().any(|(name, _)| name == "transfer-encoding") {
        return Err(RequestError::BodyTooLarge);
    }
    let Some((_, length)) = headers.iter().find(|(name, _)| name == "content-length") else {
        return Err(RequestError::BodyTooLarge);
    };
    if length.is_empty() || !length.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(RequestError::BadRequest);
    }
    let length = length
        .parse::<usize>()
        .map_err(|_| RequestError::BodyTooLarge)?;
    if length == 0 || length > MAX_JSON_BYTES {
        return Err(RequestError::BodyTooLarge);
    }
    let mut body = vec![0; length];
    read_exact_deadline(reader, &mut body, deadline)?;
    Ok(body)
}

fn request_path(target: &str) -> &str {
    if target.starts_with("http://") || target.starts_with("https://") {
        let after_scheme = target
            .split_once("://")
            .map(|(_, rest)| rest)
            .unwrap_or(target);
        return after_scheme.find('/').map_or("/", |index| {
            after_scheme[index..]
                .split(['?', '#'])
                .next()
                .unwrap_or("/")
        });
    }
    target.split(['?', '#']).next().unwrap_or(target)
}

struct Response {
    status: u16,
    content_type: Option<&'static str>,
    body: Vec<u8>,
    headers: Vec<(String, String)>,
}

impl Response {
    fn json(status: u16, value: serde_json::Value, cors: Vec<(String, String)>) -> Self {
        Self {
            status,
            content_type: Some("application/json"),
            body: serde_json::to_vec(&value).unwrap_or_else(|_| b"{}".to_vec()),
            headers: cors,
        }
    }

    fn empty(status: u16, cors: Vec<(String, String)>) -> Self {
        Self {
            status,
            content_type: None,
            body: Vec::new(),
            headers: cors,
        }
    }

    fn error(status: u16, code: &str, message: Option<&str>, cors: Vec<(String, String)>) -> Self {
        let body = if let Some(message) = message {
            json!({ "error": code, "message": message })
        } else {
            json!({ "error": code })
        };
        Self::json(status, body, cors)
    }
}

struct RequestOutcome {
    response: Response,
    quit: bool,
}

impl RequestOutcome {
    fn response(response: Response) -> Self {
        Self {
            response,
            quit: false,
        }
    }

    fn quit(response: Response) -> Self {
        Self {
            response,
            quit: true,
        }
    }
}

fn error_response(error: &RequestError, cors: Vec<(String, String)>) -> Response {
    match error {
        RequestError::HeadersTooLarge => Response::error(431, "headers-too-large", None, cors),
        RequestError::BodyTooLarge => Response::error(413, "body-too-large", None, cors),
        _ => Response::error(400, "bad-request", None, cors),
    }
}

fn pairing_token(library_directory: &Path) -> Option<String> {
    let bytes = fs::read(library_directory.join("pairing_token")).ok()?;
    let value = String::from_utf8(bytes).ok()?;
    if token_file_looks_valid(&value) {
        Some(value.trim().to_string())
    } else {
        None
    }
}

fn preflight_headers(cors: &[(String, String)]) -> Vec<(String, String)> {
    let mut headers = cors.to_vec();
    headers.push((
        "Access-Control-Allow-Methods".to_string(),
        "GET, POST, OPTIONS".to_string(),
    ));
    headers.push((
        "Access-Control-Allow-Headers".to_string(),
        "Authorization, Content-Type".to_string(),
    ));
    headers.push(("Access-Control-Max-Age".to_string(), "600".to_string()));
    headers
}

fn handle_request(
    request: &RequestHead,
    state: &ServerState,
    reader: &mut impl BufRead,
) -> Option<RequestOutcome> {
    if duplicate_header(request, "host") || !host_allowed(header(request, "host"), state.port) {
        return Some(RequestOutcome::response(Response::error(
            403,
            "host-not-allowed",
            None,
            Vec::new(),
        )));
    }

    let origin = header(request, "origin");
    let cors = cors_headers(origin);
    if request.method == "OPTIONS" {
        return Some(RequestOutcome::response(Response::empty(
            204,
            preflight_headers(&cors),
        )));
    }
    if !origin_allowed(origin) {
        return Some(RequestOutcome::response(Response::error(
            403,
            "origin-not-allowed",
            None,
            cors,
        )));
    }

    let path = request_path(&request.target);
    let token = pairing_token(&state.library_directory);
    let authorized = bearer_token(header(request, "authorization"))
        .zip(token.as_deref())
        .is_some_and(|(presented, expected)| tokens_equal(presented, expected));
    if !authorized {
        return Some(RequestOutcome::response(Response::error(
            401,
            "unauthorized",
            None,
            cors,
        )));
    }

    if path == "/v1/quit" {
        if request.method != "POST" {
            return Some(RequestOutcome::response(Response::error(
                404,
                "not-found",
                None,
                cors,
            )));
        }
        if origin.is_some() {
            return Some(RequestOutcome::response(Response::error(
                403,
                "origin-not-allowed",
                None,
                cors,
            )));
        }
        return Some(RequestOutcome::quit(Response::json(
            202,
            json!({ "status": "quitting" }),
            cors,
        )));
    }

    if !state.rate_limiter.allow() {
        let mut headers = cors;
        headers.push(("Retry-After".to_string(), "60".to_string()));
        return Some(RequestOutcome::response(Response::error(
            429,
            "rate-limited",
            None,
            headers,
        )));
    }

    if request.method == "GET" && path == "/v1/health" {
        return Some(RequestOutcome::response(Response::json(
            200,
            json!({ "status": "ok" }),
            cors,
        )));
    }
    if request.method != "POST" || path != "/v1/captures" {
        return Some(RequestOutcome::response(Response::error(
            404,
            "not-found",
            None,
            cors,
        )));
    }

    let content_type = header(request, "content-type")
        .and_then(|value| value.split(';').next())
        .map(|value| value.trim().to_ascii_lowercase());
    if content_type.as_deref() != Some("application/json") {
        return Some(RequestOutcome::response(Response::error(
            415,
            "json-only",
            None,
            cors,
        )));
    }
    let body = match read_body(reader, &request.headers, request.deadline) {
        Ok(body) => body,
        Err(RequestError::Timeout | RequestError::UnexpectedEnd) => return None,
        Err(error) => {
            return Some(RequestOutcome::response(error_response(&error, cors)));
        }
    };
    let payload = match validate_capture_payload(&body) {
        Ok(payload) => payload,
        Err(error) => {
            return Some(RequestOutcome::response(Response::error(
                422,
                "invalid-capture",
                Some(error.message()),
                cors,
            )));
        }
    };
    if let Err(error) = state.inbox.write_capture(&payload, "browser extension") {
        let invalid = error.kind() == io::ErrorKind::InvalidData;
        let message = invalid.then(|| error.to_string());
        log::warn("a capture could not be kept", Some(&error));
        return Some(RequestOutcome::response(Response::error(
            if invalid { 422 } else { 503 },
            if invalid {
                "invalid-capture"
            } else {
                "storage-unavailable"
            },
            message.as_deref(),
            cors,
        )));
    }
    log::info("capture kept for inkling");
    if state.wake {
        if let Err(error) = state.launcher.launch(true) {
            log::warn("capture kept, but inkling could not start", Some(&error));
        }
    }
    Some(RequestOutcome::response(Response::json(
        202,
        json!({ "status": "accepted" }),
        cors,
    )))
}

fn write_outcome(
    writer: &mut impl Write,
    outcome: &RequestOutcome,
    quit: &(dyn Fn() + Send + Sync),
) -> io::Result<()> {
    let written = write_response(writer, &outcome.response);
    if outcome.quit {
        quit();
    }
    written
}

fn write_response(writer: &mut impl Write, response: &Response) -> io::Result<()> {
    let reason = match response.status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Status",
    };
    write!(writer, "HTTP/1.1 {} {}\r\n", response.status, reason)?;
    if let Some(content_type) = response.content_type {
        write!(writer, "Content-Type: {content_type}\r\n")?;
    }
    write!(writer, "Content-Length: {}\r\n", response.body.len())?;
    write!(writer, "Connection: close\r\n")?;
    for (name, value) in &response.headers {
        write!(writer, "{name}: {value}\r\n")?;
    }
    write!(writer, "\r\n")?;
    writer.write_all(&response.body)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inbox::valid_inbox_file_name;
    use serde_json::Value;
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::net::Shutdown;
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
    use std::sync::Mutex;

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            // Tests run in parallel and the clock can read the same for two of them (macOS
            // counts microseconds). A shared directory shares, then deletes, one pairing token,
            // and the server answers 401 before reading a large body: a broken pipe or reset.
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "inkling-companion-http-test-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, AtomicOrdering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    struct BrokenWriter;

    impl Write for BrokenWriter {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "client disconnected",
            ))
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "client disconnected",
            ))
        }
    }

    struct RecordingLauncher {
        calls: Mutex<Vec<bool>>,
    }

    impl InklingLauncher for RecordingLauncher {
        fn launch(&self, import_inbox: bool) -> io::Result<()> {
            self.calls.lock().unwrap().push(import_inbox);
            Ok(())
        }
    }

    struct TestServer {
        server: CompanionServer,
        launcher: Arc<RecordingLauncher>,
        quits: Arc<AtomicUsize>,
        directory: TestDirectory,
        token: String,
    }

    fn start_test_server(wake: bool) -> TestServer {
        let directory = TestDirectory::new();
        let token = "a".repeat(64);
        fs::write(directory.path().join("pairing_token"), &token).unwrap();
        let launcher = Arc::new(RecordingLauncher {
            calls: Mutex::new(Vec::new()),
        });
        let quits = Arc::new(AtomicUsize::new(0));
        let quit_recording = Arc::clone(&quits);
        let server = start(ServerConfig {
            library_directory: directory.path().to_path_buf(),
            launcher: launcher.clone(),
            wake,
            port: 0,
            quit: Arc::new(move || {
                quit_recording.fetch_add(1, AtomicOrdering::SeqCst);
            }),
        })
        .unwrap();
        TestServer {
            server,
            launcher,
            quits,
            directory,
            token,
        }
    }

    impl Drop for TestServer {
        fn drop(&mut self) {
            self.server.stop();
        }
    }

    fn raw_request(port: u16, bytes: &[u8]) -> (u16, HashMap<String, String>, Vec<u8>) {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        stream.write_all(bytes).unwrap();
        let _ = stream.shutdown(Shutdown::Write);
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();
        let split = response
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .unwrap();
        let head = String::from_utf8(response[..split].to_vec()).unwrap();
        let mut lines = head.split("\r\n");
        let status = lines
            .next()
            .unwrap()
            .split(' ')
            .nth(1)
            .unwrap()
            .parse::<u16>()
            .unwrap();
        let mut headers = HashMap::new();
        for line in lines {
            let (name, value) = line.split_once(':').unwrap();
            headers.insert(name.to_ascii_lowercase(), value.trim().to_string());
        }
        (status, headers, response[split + 4..].to_vec())
    }

    fn request(
        port: u16,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> (u16, HashMap<String, String>, Vec<u8>) {
        let mut bytes =
            format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n").into_bytes();
        for (name, value) in headers {
            bytes.extend_from_slice(format!("{name}: {value}\r\n").as_bytes());
        }
        if method == "POST" {
            bytes.extend_from_slice(format!("Content-Length: {}\r\n", body.len()).as_bytes());
        }
        bytes.extend_from_slice(b"\r\n");
        bytes.extend_from_slice(body);
        raw_request(port, &bytes)
    }

    fn note_payload() -> Vec<u8> {
        br#"{"version":1,"kind":"note","text":"companion smoke note"}"#.to_vec()
    }

    fn auth(token: &str) -> String {
        format!("Bearer {token}")
    }

    fn start_idle_server(directory: &TestDirectory) -> CompanionServer {
        fs::write(directory.path().join("pairing_token"), "a".repeat(64)).unwrap();
        let launcher = Arc::new(RecordingLauncher {
            calls: Mutex::new(Vec::new()),
        });
        start(ServerConfig {
            library_directory: directory.path().to_path_buf(),
            launcher,
            wake: false,
            port: 0,
            quit: Arc::new(|| {}),
        })
        .unwrap()
    }

    fn stop_within(server: CompanionServer, timeout: Duration) -> bool {
        let (stopped, stopping) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let mut server = server;
            server.stop();
            let _ = stopped.send(());
        });
        stopping.recv_timeout(timeout).is_ok()
    }

    #[test]
    fn repeated_stops_do_not_wait_for_another_connection() {
        for _ in 0..128 {
            let directory = TestDirectory::new();
            let server = start_idle_server(&directory);
            assert!(
                stop_within(server, Duration::from_millis(250)),
                "stopping the server did not finish within 250ms"
            );
        }
    }

    #[test]
    fn stopping_does_not_wait_for_a_worker_connection() {
        let directory = TestDirectory::new();
        let server = start_idle_server(&directory);
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, server.port())).unwrap();
        stream.write_all(b"GET /v1/health HTTP/1.1\r\n").unwrap();

        assert!(
            stop_within(server, Duration::from_millis(250)),
            "stopping the server waited for a connection still being read"
        );
    }

    #[test]
    fn dropping_a_stopped_server_does_not_connect_to_its_old_port() {
        let directory = TestDirectory::new();
        fs::write(directory.path().join("pairing_token"), "a".repeat(64)).unwrap();
        let launcher = Arc::new(RecordingLauncher {
            calls: Mutex::new(Vec::new()),
        });
        let mut server = start(ServerConfig {
            library_directory: directory.path().to_path_buf(),
            launcher,
            wake: false,
            port: 0,
            quit: Arc::new(|| {}),
        })
        .unwrap();
        let port = server.port();
        server.stop();

        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).unwrap();
        listener.set_nonblocking(true).unwrap();
        drop(server);
        match listener.accept() {
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            result => panic!("dropping the stopped server connected again: {result:?}"),
        }
    }

    #[test]
    fn capture_intake_requires_the_loopback_host_origin_and_bearer_token() {
        let test = start_test_server(true);
        let port = test.server.port();
        let authorization = auth(&test.token);

        let (status, _, _) = raw_request(
            port,
            format!(
                "GET /v1/health HTTP/1.1\r\nHost: rebound.example:{port}\r\nAuthorization: {authorization}\r\n\r\n"
            )
            .as_bytes(),
        );
        assert_eq!(status, 403);
        let (status, _, _) = raw_request(
            port,
            format!(
                "GET /v1/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nHost: 127.0.0.1:{port}\r\nAuthorization: {authorization}\r\n\r\n"
            )
            .as_bytes(),
        );
        assert_eq!(status, 403);
        let (status, _, _) = request(
            port,
            "GET",
            "/v1/health",
            &[("Authorization", "Bearer wrong")],
            b"",
        );
        assert_eq!(status, 401);
        let (status, _, _) = request(
            port,
            "GET",
            "/v1/health",
            &[
                ("Authorization", &authorization),
                ("Origin", "https://example.com"),
            ],
            b"",
        );
        assert_eq!(status, 403);
        let (status, headers, body) = request(
            port,
            "GET",
            "/v1/health",
            &[
                ("Authorization", &authorization),
                ("Origin", "chrome-extension://abcdef"),
            ],
            b"",
        );
        assert_eq!(status, 200);
        assert_eq!(
            headers["access-control-allow-origin"],
            "chrome-extension://abcdef"
        );
        assert_eq!(body, br#"{"status":"ok"}"#);

        let (status, headers, _) = request(
            port,
            "OPTIONS",
            "/v1/captures",
            &[
                ("Origin", "chrome-extension://abcdef"),
                ("Access-Control-Request-Method", "POST"),
                (
                    "Access-Control-Request-Headers",
                    "Authorization, Content-Type",
                ),
            ],
            b"",
        );
        assert_eq!(status, 204);
        assert_eq!(
            headers["access-control-allow-methods"],
            "GET, POST, OPTIONS"
        );
        assert_eq!(
            headers["access-control-allow-headers"],
            "Authorization, Content-Type"
        );
    }

    #[test]
    fn a_valid_capture_is_written_before_waking_inkling() {
        let test = start_test_server(true);
        let port = test.server.port();
        let authorization = auth(&test.token);
        let (status, _, body) = request(
            port,
            "POST",
            "/v1/captures?ignored=1",
            &[
                ("Authorization", &authorization),
                ("Content-Type", "application/json; charset=utf-8"),
            ],
            &note_payload(),
        );
        assert_eq!(status, 202);
        assert_eq!(body, br#"{"status":"accepted"}"#);
        assert_eq!(*test.launcher.calls.lock().unwrap(), vec![true]);

        let entries = fs::read_dir(test.directory.path().join("inbox"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(entries.len(), 1);
        assert!(valid_inbox_file_name(&entries[0]));
        let written: Value = serde_json::from_str(
            &fs::read_to_string(test.directory.path().join("inbox").join(&entries[0])).unwrap(),
        )
        .unwrap();
        assert_eq!(written["source"], "browser extension");
        assert_eq!(written["payload"]["kind"], "note");
        assert_eq!(written["payload"]["text"], "companion smoke note");
    }

    #[test]
    fn authenticated_requests_are_rate_limited_after_sixty_a_minute() {
        let test = start_test_server(true);
        let port = test.server.port();
        let authorization = auth(&test.token);
        for _ in 0..60 {
            let (status, _, _) = request(
                port,
                "GET",
                "/v1/health",
                &[("Authorization", &authorization)],
                b"",
            );
            assert_eq!(status, 200);
        }
        let (status, headers, body) = request(
            port,
            "GET",
            "/v1/health",
            &[("Authorization", &authorization)],
            b"",
        );
        assert_eq!(status, 429);
        assert_eq!(headers["retry-after"], "60");
        let error: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(error["error"], "rate-limited");
    }

    #[test]
    fn wake_can_be_disabled_explicitly() {
        let test = start_test_server(false);
        let port = test.server.port();
        let authorization = auth(&test.token);
        let (status, _, _) = request(
            port,
            "POST",
            "/v1/captures",
            &[
                ("Authorization", &authorization),
                ("Content-Type", "application/json"),
            ],
            &note_payload(),
        );
        assert_eq!(status, 202);
        assert!(test.launcher.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn malformed_and_invalid_captures_leave_the_inbox_empty() {
        let test = start_test_server(true);
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../packages/contracts/fixtures/inbox/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee.json");
        let bytes = fs::read(fixture).unwrap();
        let authorization = auth(&test.token);
        let (status, _, body) = request(
            test.server.port(),
            "POST",
            "/v1/captures",
            &[
                ("Authorization", &authorization),
                ("Content-Type", "application/json"),
            ],
            &bytes,
        );
        assert_eq!(status, 422);
        let error: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(error["error"], "invalid-capture");
        assert_eq!(
            fs::read_dir(test.directory.path().join("inbox"))
                .unwrap()
                .count(),
            0
        );
    }

    #[test]
    fn a_content_length_over_the_shared_cap_is_rejected_before_the_body_is_read() {
        let test = start_test_server(true);
        let port = test.server.port();
        let oversized = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../packages/contracts/fixtures/inbox/ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff.json");
        let length = fs::metadata(oversized).unwrap().len() as usize;
        assert!(length > MAX_JSON_BYTES);
        let authorization = auth(&test.token);
        let bytes = format!(
            "POST /v1/captures HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: {authorization}\r\nContent-Type: application/json\r\nContent-Length: {length}\r\n\r\n"
        );
        let (status, _, body) = raw_request(port, bytes.as_bytes());
        assert_eq!(status, 413);
        let error: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(error["error"], "body-too-large");
    }

    #[test]
    fn an_empty_capture_body_is_rejected_like_the_receiver_rejects_it() {
        let test = start_test_server(true);
        let authorization = auth(&test.token);
        let (status, _, body) = request(
            test.server.port(),
            "POST",
            "/v1/captures",
            &[
                ("Authorization", &authorization),
                ("Content-Type", "application/json"),
            ],
            b"",
        );
        assert_eq!(status, 413);
        let error: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(error["error"], "body-too-large");
    }

    #[test]
    fn authentication_happens_before_a_capture_body_is_read() {
        let test = start_test_server(true);
        let port = test.server.port();
        let bytes = format!(
            "POST /v1/captures HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer wrong\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            MAX_JSON_BYTES + 1
        );
        let (status, _, body) = raw_request(port, bytes.as_bytes());
        assert_eq!(status, 401);
        let error: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(error["error"], "unauthorized");
    }

    #[test]
    fn a_capture_whose_envelope_would_exceed_the_inbox_cap_is_rejected() {
        let test = start_test_server(true);
        let authorization = auth(&test.token);
        let empty_payload = serde_json::to_vec(&serde_json::json!({
            "version": 1,
            "kind": "note",
            "text": "",
        }))
        .unwrap();
        let payload = serde_json::json!({
            "version": 1,
            "kind": "note",
            "text": "x".repeat(MAX_JSON_BYTES - 1 - empty_payload.len()),
        });
        let bytes = serde_json::to_vec(&payload).unwrap();
        assert_eq!(bytes.len(), MAX_JSON_BYTES - 1);

        let (status, _, body) = request(
            test.server.port(),
            "POST",
            "/v1/captures",
            &[
                ("Authorization", &authorization),
                ("Content-Type", "application/json"),
            ],
            &bytes,
        );

        assert_eq!(status, 422);
        let error: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(error["error"], "invalid-capture");
        assert_eq!(
            fs::read_dir(test.directory.path().join("inbox"))
                .unwrap()
                .count(),
            0
        );
        assert!(test.launcher.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn quit_requires_the_token_and_a_local_request_without_an_origin() {
        let test = start_test_server(true);
        let port = test.server.port();
        let authorization = auth(&test.token);
        let (status, _, _) = request(
            port,
            "POST",
            "/v1/quit",
            &[("Authorization", "Bearer wrong")],
            b"",
        );
        assert_eq!(status, 401);
        let (status, _, _) = request(
            port,
            "POST",
            "/v1/quit",
            &[("Authorization", &authorization), ("Origin", "null")],
            b"",
        );
        assert_eq!(status, 403);
        assert_eq!(test.quits.load(AtomicOrdering::SeqCst), 0);

        let (status, _, body) = request(
            port,
            "POST",
            "/v1/quit",
            &[("Authorization", &authorization)],
            b"",
        );
        assert_eq!(status, 202);
        assert_eq!(body, br#"{"status":"quitting"}"#);
        assert_eq!(test.quits.load(AtomicOrdering::SeqCst), 1);
    }

    #[test]
    fn an_accepted_quit_is_not_suppressed_when_the_response_write_fails() {
        let outcome = RequestOutcome::quit(Response::json(
            202,
            json!({ "status": "quitting" }),
            Vec::new(),
        ));
        let quits = Arc::new(AtomicUsize::new(0));
        let quit_recording = Arc::clone(&quits);
        let quit = move || {
            quit_recording.fetch_add(1, AtomicOrdering::SeqCst);
        };
        let mut writer = BrokenWriter;

        assert!(write_outcome(&mut writer, &outcome, &quit).is_err());
        assert_eq!(quits.load(AtomicOrdering::SeqCst), 1);
    }

    #[test]
    fn the_pairing_token_is_read_again_for_each_request() {
        let test = start_test_server(true);
        let port = test.server.port();
        let old_authorization = auth(&test.token);
        let (status, _, _) = request(
            port,
            "GET",
            "/v1/health",
            &[("Authorization", &old_authorization)],
            b"",
        );
        assert_eq!(status, 200);
        let next_token = "b".repeat(64);
        fs::write(test.directory.path().join("pairing_token"), &next_token).unwrap();
        let (status, _, _) = request(
            port,
            "GET",
            "/v1/health",
            &[("Authorization", &old_authorization)],
            b"",
        );
        assert_eq!(status, 401);
        let next_authorization = auth(&next_token);
        let (status, _, _) = request(
            port,
            "GET",
            "/v1/health",
            &[("Authorization", &next_authorization)],
            b"",
        );
        assert_eq!(status, 200);
    }

    #[test]
    fn the_companion_port_matches_the_shared_contract() {
        let contract = fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../packages/contracts/src/capture.ts"),
        )
        .unwrap();
        assert!(contract.contains("captureCompanionPort = 47872"));
        assert_eq!(crate::COMPANION_PORT, 47872);
    }
}
