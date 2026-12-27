//! What the two HTTP servers share: `web.rs`, for a person's browser, and `receiver.rs`, for the
//! browser extension and local programs. Both listen on this computer alone.

use crate::log;
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt, Empty, Full};
use hyper::body::{Bytes, Incoming};
use hyper::header::{HeaderMap, HeaderName};
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde_json::json;
use std::convert::Infallible;
use std::future::Future;
use std::io;
use std::rc::Rc;
use std::time::{Duration, Instant};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinHandle;

pub type Body = UnsyncBoxBody<Bytes, io::Error>;

pub fn empty() -> Body {
    Empty::new().map_err(|never| match never {}).boxed_unsync()
}

pub fn full(bytes: impl Into<Bytes>) -> Body {
    Full::new(bytes.into())
        .map_err(|never| match never {})
        .boxed_unsync()
}

pub fn plain(status: StatusCode) -> Response<Body> {
    let mut response = Response::new(empty());
    *response.status_mut() = status;
    response
}

pub fn text(headers: &HeaderMap, name: HeaderName) -> Option<&str> {
    headers.get(name)?.to_str().ok()
}

/// Looks at every byte, so the time taken says nothing of where two secrets differ.
pub fn is_same_secret(given: &str, expected: &str) -> bool {
    !expected.is_empty()
        && given.len() == expected.len()
        && std::hint::black_box(
            given
                .bytes()
                .zip(expected.bytes())
                .fold(0, |differing, (a, b)| differing | (a ^ b)),
        ) == 0
}

/// Lets through so many in a minute.
pub struct Limiter {
    most: usize,
    taken: Vec<Instant>,
}

impl Limiter {
    pub fn new(most: usize) -> Self {
        Limiter {
            most,
            taken: Vec::new(),
        }
    }

    pub fn allows(&mut self) -> bool {
        self.taken
            .retain(|time| time.elapsed() < Duration::from_secs(60));
        let allowed = self.taken.len() < self.most;
        if allowed {
            self.taken.push(Instant::now());
        }
        allowed
    }
}

/// An open port and what it is answering.
pub struct Listening {
    pub port: u16,
    accepting: JoinHandle<()>,
    open: watch::Sender<()>,
}

/// Answers every request to `listener` through `answer`.
pub fn listen<Answer, Answered>(listener: TcpListener, answer: Answer) -> io::Result<Listening>
where
    Answer: Fn(Request<Incoming>) -> Answered + 'static,
    Answered: Future<Output = Response<Body>> + 'static,
{
    let port = listener.local_addr()?.port();
    let (open, _) = watch::channel(());
    let accepting = tokio::task::spawn_local(accept(listener, Rc::new(answer), open.subscribe()));
    Ok(Listening {
        port,
        accepting,
        open,
    })
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.accepting.abort();
    }
}

impl Listening {
    /// Frees the port, and gives requests already in `patience` to finish.
    pub async fn close(mut self, patience: Duration) {
        // The port is free once the task that held it is gone.
        self.accepting.abort();
        let _ = (&mut self.accepting).await;
        self.open.send_replace(());
        let _ = tokio::time::timeout(patience, self.open.closed()).await;
    }
}

async fn accept<Answer, Answered>(
    listener: TcpListener,
    answer: Rc<Answer>,
    open: watch::Receiver<()>,
) where
    Answer: Fn(Request<Incoming>) -> Answered + 'static,
    Answered: Future<Output = Response<Body>> + 'static,
{
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                tokio::task::spawn_local(connection(stream, answer.clone(), open.clone()));
            }
            Err(error) => {
                // Such as too many open files, which the next turn would only meet again.
                log::failed("a connection could not be taken", &error);
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
    }
}

async fn connection<Answer, Answered>(
    stream: TcpStream,
    answer: Rc<Answer>,
    mut open: watch::Receiver<()>,
) where
    Answer: Fn(Request<Incoming>) -> Answered + 'static,
    Answered: Future<Output = Response<Body>> + 'static,
{
    let service = service_fn(|request| {
        let answered = answer(request);
        async move { Ok::<_, Infallible>(answered.await) }
    });
    let serving = hyper::server::conn::http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(Duration::from_secs(10))
        .serve_connection(TokioIo::new(stream), service)
        .with_upgrades();
    let mut serving = std::pin::pin!(serving);
    tokio::select! {
        // However one ends, the other side is gone.
        _ = &mut serving => return,
        _ = open.changed() => serving.as_mut().graceful_shutdown(),
    }
    tokio::select! {
        _ = serving => {}
        // Whoever closed the port has waited long enough.
        _ = open.changed() => {}
    }
}

/// The port as a log line shows it, with whether it is another than the one asked for.
pub fn opened(event: &str, port: u16, has_moved: bool) {
    log::info(
        event,
        json!({ "port": port, "moved": has_moved.then_some(true) }),
    );
}
