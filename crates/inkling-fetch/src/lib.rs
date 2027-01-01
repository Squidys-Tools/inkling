//! SSRF-hardened async HTTP fetcher with DNS IP validation, bounded redirect
//! walking, streaming response size caps, and strict timeouts.

use inkling_core::{UrlError, is_safe_fetch_ip, parse_safe_http_url};
use reqwest::header::{
    AUTHORIZATION, CONTENT_TYPE, COOKIE, HeaderMap, HeaderName, HeaderValue, LOCATION,
    PROXY_AUTHORIZATION,
};
use reqwest::{Client, redirect};
use std::net::SocketAddr;
use std::time::Duration;
use thiserror::Error;
use url::Url;

/// Maximum response body size accepted for HTML/text fetches (8 MiB).
pub const MAX_HTML_BYTES: usize = 8 * 1024 * 1024;
/// Maximum response body size accepted for binary media fetches (32 MiB).
pub const MAX_MEDIA_BYTES: usize = 32 * 1024 * 1024;
/// Maximum number of HTTP redirects followed per fetch.
pub const MAX_REDIRECTS: usize = 5;
/// Default connection pool idle timeout for outbound HTTP fetches.
pub const DEFAULT_POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(60);
/// Default maximum idle keep-alive connections retained per host.
pub const DEFAULT_POOL_MAX_IDLE_PER_HOST: usize = 4;
/// Default TCP keep-alive probe interval for outbound fetches.
pub const DEFAULT_TCP_KEEPALIVE: Duration = Duration::from_secs(30);
/// Upper bound on TCP connection establishment timeout.
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Upper ceiling on initial `Vec::with_capacity` preallocation from untrusted `Content-Length`.
pub const MAX_INITIAL_BODY_PREALLOC_BYTES: usize = 1024 * 1024;

#[derive(Debug, Error)]
pub enum FetchError {
    /// The reason stays out of the message, which is logged, as it can name the address.
    #[error("blocked unsafe url")]
    UnsafeUrl(#[from] UrlError),
    #[error("dns resolution returned blocked or private ip address")]
    BlockedIp,
    #[error("too many redirects (limit {MAX_REDIRECTS})")]
    TooManyRedirects,
    #[error("blocked redirect scheme downgrade from `{from}` to `{to}`")]
    SchemeDowngrade { from: String, to: String },
    #[error("response body exceeded limit of {limit} bytes")]
    ResponseTooLarge { limit: usize },
    #[error(
        "disallowed response content-type: {}",
        actual.as_deref().unwrap_or("<missing>")
    )]
    DisallowedContentType { actual: Option<String> },
    #[error("http status {status}")]
    HttpStatus { status: u16 },
    #[error("network error: {0}")]
    Transport(#[source] reqwest::Error),
    #[error("dns error: {0}")]
    Dns(#[from] std::io::Error),
}

/// Errors are logged and kept with their job, and neither may name what a person saved.
impl From<reqwest::Error> for FetchError {
    fn from(error: reqwest::Error) -> Self {
        Self::Transport(error.without_url())
    }
}

#[derive(Debug, Clone)]
pub struct FetchOptions {
    pub timeout: Duration,
    pub max_bytes: usize,
    pub user_agent: String,
    /// Allow loopback targets only in explicit local integration tests.
    pub allow_private_ips: bool,
}

impl Default for FetchOptions {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(15),
            max_bytes: MAX_HTML_BYTES,
            user_agent: format!(
                "Inkling/{} (+https://getinkling.dev)",
                env!("CARGO_PKG_VERSION")
            ),
            allow_private_ips: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FetchedDocument {
    pub final_url: String,
    pub status: u16,
    pub content_type: Option<String>,
    pub bytes: Vec<u8>,
}

impl FetchedDocument {
    /// Decodes the response body as lossy UTF-8 text.
    #[must_use]
    pub fn text_lossy(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }
}

/// Header names stripped automatically whenever a redirect crosses an origin boundary.
pub const SENSITIVE_REDIRECT_HEADERS: [&str; 4] = [
    "authorization",
    "proxy-authorization",
    "cookie",
    "x-api-key",
];

/// Configurable SSRF-hardened async HTTP fetcher.
///
/// Enforces URL validation, DNS IP pinning, scheme-downgrade protection, and response size caps.
#[derive(Debug, Clone, Default)]
pub struct SafeFetcher {
    options: FetchOptions,
    headers: HeaderMap,
    allowed_content_types: Option<Vec<String>>,
}

impl SafeFetcher {
    /// Creates a new [`SafeFetcher`] with the given [`FetchOptions`].
    #[must_use]
    pub fn new(options: FetchOptions) -> Self {
        Self {
            options,
            headers: HeaderMap::new(),
            allowed_content_types: None,
        }
    }

    /// Overrides the maximum response body byte cap.
    #[must_use]
    pub const fn with_max_bytes(mut self, max_bytes: usize) -> Self {
        self.options.max_bytes = max_bytes;
        self
    }

    /// Restricts accepted responses to media types matching `allowlist`
    /// (exact types such as `"text/html"` or type wildcards such as `"image/*"`).
    #[must_use]
    pub fn with_allowed_content_types(mut self, allowlist: Vec<String>) -> Self {
        self.allowed_content_types = Some(allowlist);
        self
    }

    /// Adds a request header sent on the initial hop and same-origin redirects.
    /// Sensitive headers (`Authorization`, `Proxy-Authorization`, `Cookie`, `X-Api-Key`)
    /// are automatically stripped on cross-origin redirects.
    #[must_use]
    pub fn with_header(mut self, name: HeaderName, value: HeaderValue) -> Self {
        self.headers.insert(name, value);
        self
    }

    /// Returns a reference to the configured [`FetchOptions`].
    #[must_use]
    pub const fn options(&self) -> &FetchOptions {
        &self.options
    }

    /// Fetches `raw_url` under all configured security controls.
    pub async fn fetch(&self, raw_url: &str) -> Result<FetchedDocument, FetchError> {
        let allow_refs: Option<Vec<&str>> = self
            .allowed_content_types
            .as_ref()
            .map(|list| list.iter().map(String::as_str).collect());
        fetch_url_checked(raw_url, &self.options, &self.headers, allow_refs.as_deref()).await
    }
}

/// Validates an optional `Content-Type` header against an allowlist of exact media types
/// (e.g. `"text/html"`, `"application/pdf"`) or type wildcards (e.g. `"image/*"`).
///
/// An empty allowlist accepts any content type. When non-empty, missing or unmatched
/// media types return [`FetchError::DisallowedContentType`].
pub fn validate_content_type_allowlist(
    content_type: Option<&str>,
    allowlist: &[&str],
) -> Result<(), FetchError> {
    if allowlist.is_empty() {
        return Ok(());
    }
    let Some(actual) = content_type.and_then(parse_content_type_slice) else {
        return Err(FetchError::DisallowedContentType { actual: None });
    };
    let matched = allowlist.iter().any(|allowed| {
        let pattern = allowed.trim();
        pattern.strip_suffix("/*").map_or_else(
            || actual.eq_ignore_ascii_case(pattern),
            |prefix| {
                actual.split_once('/').is_some_and(|(kind, subtype)| {
                    !subtype.is_empty() && kind.eq_ignore_ascii_case(prefix)
                })
            },
        )
    });
    if matched {
        Ok(())
    } else {
        Err(FetchError::DisallowedContentType {
            actual: Some(actual.to_ascii_lowercase()),
        })
    }
}

/// Returns `true` when `a` and `b` share the same scheme, normalized host, and effective port.
#[must_use]
pub fn is_same_origin(a: &Url, b: &Url) -> bool {
    a.scheme().eq_ignore_ascii_case(b.scheme())
        && a.port_or_known_default() == b.port_or_known_default()
        && match (a.host_str(), b.host_str()) {
            (Some(ha), Some(hb)) => ha.eq_ignore_ascii_case(hb),
            _ => false,
        }
}

/// Removes sensitive authentication and session headers from `headers` when redirecting
/// across origins (`!is_same_origin(from, to)`).
pub fn strip_sensitive_headers_on_cross_origin(from: &Url, to: &Url, headers: &mut HeaderMap) {
    if is_same_origin(from, to) {
        return;
    }
    headers.remove(AUTHORIZATION);
    headers.remove(PROXY_AUTHORIZATION);
    headers.remove(COOKIE);
    headers.remove("x-api-key");
}

/// Returns `true` when redirecting from `from` to `to` downgrades HTTPS to plaintext HTTP.
#[must_use]
pub fn is_scheme_downgrade(from: &Url, to: &Url) -> bool {
    from.scheme().eq_ignore_ascii_case("https") && to.scheme().eq_ignore_ascii_case("http")
}

/// Validates every resolved socket address for `url` against `is_safe_fetch_ip`.
///
/// # Errors
/// Returns [`FetchError::BlockedIp`] if any resolved IP is private, loopback,
/// link-local, or otherwise unsafe, or [`FetchError::Dns`] on lookup failure.
pub async fn resolve_and_validate_host(
    url: &Url,
    allow_private_ips: bool,
) -> Result<Vec<SocketAddr>, FetchError> {
    let host = url
        .host_str()
        .ok_or_else(|| FetchError::UnsafeUrl(UrlError::Invalid("missing host".to_owned())))?;
    let port = url.port_or_known_default().unwrap_or(80);
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host, port)).await?.collect();
    if addrs.is_empty() {
        return Err(FetchError::BlockedIp);
    }
    if !allow_private_ips && addrs.iter().any(|addr| !is_safe_fetch_ip(addr.ip())) {
        return Err(FetchError::BlockedIp);
    }
    Ok(addrs)
}

/// Fetches a URL while validating the initial URL, every redirect hop, every
/// resolved IP address, and streaming body size against `options.max_bytes`.
///
/// # Errors
/// Returns [`FetchError`] on SSRF violations, redirect overflow, HTTP error
/// status, size overflow, or transport errors.
/// Extracts the trimmed media type slice from a `Content-Type` header without allocating,
/// stripping any `; charset=...` or other parameters.
#[must_use]
pub fn parse_content_type_slice(header_value: &str) -> Option<&str> {
    let media_type = header_value
        .split_once(';')
        .map_or(header_value, |(head, _)| head)
        .trim();
    (!media_type.is_empty()).then_some(media_type)
}

/// Checks whether a `Content-Type` header matches `expected` media type ASCII case-insensitively
/// without allocating.
#[must_use]
pub fn content_type_is(header_value: &str, expected: &str) -> bool {
    parse_content_type_slice(header_value).is_some_and(|media| media.eq_ignore_ascii_case(expected))
}

/// Extracts the normalized lowercase media type from a `Content-Type` header,
/// stripping any `; charset=...` or other parameters.
#[must_use]
pub fn parse_content_type(header_value: &str) -> Option<String> {
    let media_type = parse_content_type_slice(header_value)?;
    if media_type.bytes().any(|b| b.is_ascii_uppercase()) {
        Some(media_type.to_ascii_lowercase())
    } else {
        Some(media_type.to_owned())
    }
}

fn validate_http_url(raw: &str, allow_private_ips: bool) -> Result<Url, FetchError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(FetchError::UnsafeUrl(UrlError::Invalid(
            "empty URL".to_owned(),
        )));
    }
    if !allow_private_ips {
        return Ok(parse_safe_http_url(trimmed)?);
    }
    let parsed = Url::parse(trimmed)
        .map_err(|err| FetchError::UnsafeUrl(UrlError::Invalid(err.to_string())))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(FetchError::UnsafeUrl(UrlError::UnsupportedScheme(
                other.to_owned(),
            )));
        }
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(FetchError::UnsafeUrl(UrlError::EmbeddedCredentials));
    }
    if parsed.host_str().is_none() {
        return Err(FetchError::UnsafeUrl(UrlError::Invalid(
            "missing host".to_owned(),
        )));
    }
    Ok(parsed)
}

fn resolve_redirect_target(
    current: &Url,
    location: &str,
    allow_private_ips: bool,
) -> Result<Url, FetchError> {
    let trimmed = location.trim();
    if trimmed.is_empty() {
        return Err(FetchError::UnsafeUrl(UrlError::Invalid(
            "empty redirect location".to_owned(),
        )));
    }
    let next = current
        .join(trimmed)
        .map_err(|err| FetchError::UnsafeUrl(UrlError::Invalid(err.to_string())))?;
    let validated = validate_http_url(next.as_str(), allow_private_ips)?;
    if is_scheme_downgrade(current, &validated) {
        return Err(FetchError::SchemeDowngrade {
            from: current.scheme().to_owned(),
            to: validated.scheme().to_owned(),
        });
    }
    Ok(validated)
}

/// Computes a safe initial buffer capacity from `Content-Length`, capped by `max_bytes`
/// and [`MAX_INITIAL_BODY_PREALLOC_BYTES`].
#[must_use]
pub fn initial_body_capacity(content_length: Option<u64>, max_bytes: usize) -> usize {
    let Some(len) = content_length else {
        return 0;
    };
    usize::try_from(len)
        .unwrap_or(usize::MAX)
        .min(max_bytes)
        .min(MAX_INITIAL_BODY_PREALLOC_BYTES)
}

fn build_pinned_client(
    host: &str,
    addrs: &[SocketAddr],
    options: &FetchOptions,
) -> Result<Client, reqwest::Error> {
    Client::builder()
        .redirect(redirect::Policy::none())
        .connect_timeout(options.timeout.min(DEFAULT_CONNECT_TIMEOUT))
        .timeout(options.timeout)
        .pool_idle_timeout(DEFAULT_POOL_IDLE_TIMEOUT)
        .pool_max_idle_per_host(DEFAULT_POOL_MAX_IDLE_PER_HOST)
        .tcp_keepalive(DEFAULT_TCP_KEEPALIVE)
        .tcp_nodelay(true)
        .user_agent(&options.user_agent)
        .resolve_to_addrs(host, addrs)
        .build()
}

pub async fn fetch_url(
    raw_url: &str,
    options: &FetchOptions,
) -> Result<FetchedDocument, FetchError> {
    fetch_url_with_headers(raw_url, options, &HeaderMap::new()).await
}

/// Fetches `raw_url` with custom request headers, validating every redirect hop
/// against `url_guard` and stripping sensitive headers on cross-origin redirects.
pub async fn fetch_url_with_headers(
    raw_url: &str,
    options: &FetchOptions,
    initial_headers: &HeaderMap,
) -> Result<FetchedDocument, FetchError> {
    fetch_url_checked(raw_url, options, initial_headers, None).await
}

async fn fetch_url_checked(
    raw_url: &str,
    options: &FetchOptions,
    initial_headers: &HeaderMap,
    allowed_content_types: Option<&[&str]>,
) -> Result<FetchedDocument, FetchError> {
    let mut current = validate_http_url(raw_url, options.allow_private_ips)?;
    let mut hop_headers = initial_headers.clone();

    for hop in 0..=MAX_REDIRECTS {
        let addrs = resolve_and_validate_host(&current, options.allow_private_ips).await?;
        let host = current
            .host_str()
            .ok_or_else(|| FetchError::UnsafeUrl(UrlError::Invalid("missing host".to_owned())))?;

        // Pin DNS resolution to the already-validated IP addresses to prevent DNS rebinding.
        let client = build_pinned_client(host, &addrs, options)?;

        let mut resp = client
            .get(current.clone())
            .headers(hop_headers.clone())
            .send()
            .await?;
        let status = resp.status();

        if status.is_redirection() {
            if hop == MAX_REDIRECTS {
                return Err(FetchError::TooManyRedirects);
            }
            let Some(loc) = resp.headers().get(LOCATION).and_then(|v| v.to_str().ok()) else {
                return Err(FetchError::HttpStatus {
                    status: status.as_u16(),
                });
            };
            let next = resolve_redirect_target(&current, loc, options.allow_private_ips)?;
            strip_sensitive_headers_on_cross_origin(&current, &next, &mut hop_headers);
            current = next;
            continue;
        }

        if !status.is_success() {
            return Err(FetchError::HttpStatus {
                status: status.as_u16(),
            });
        }

        let content_type = resp
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_type);

        if let Some(allowlist) = allowed_content_types {
            validate_content_type_allowlist(content_type.as_deref(), allowlist)?;
        }

        if let Some(len) = resp.content_length()
            && usize::try_from(len).unwrap_or(usize::MAX) > options.max_bytes
        {
            return Err(FetchError::ResponseTooLarge {
                limit: options.max_bytes,
            });
        }

        let mut bytes = Vec::with_capacity(initial_body_capacity(
            resp.content_length(),
            options.max_bytes,
        ));
        while let Some(chunk) = resp.chunk().await? {
            if bytes.len().saturating_add(chunk.len()) > options.max_bytes {
                return Err(FetchError::ResponseTooLarge {
                    limit: options.max_bytes,
                });
            }
            bytes.extend_from_slice(&chunk);
        }

        return Ok(FetchedDocument {
            final_url: current.into(),
            status: status.as_u16(),
            content_type,
            bytes,
        });
    }

    Err(FetchError::TooManyRedirects)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod logged_message_tests {
    use super::*;

    #[tokio::test]
    async fn a_failed_fetch_does_not_name_the_address() {
        // Nothing listens on a port that was just given back.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|listener| listener.local_addr())
            .expect("port")
            .port();
        let options = FetchOptions {
            allow_private_ips: true,
            ..FetchOptions::default()
        };
        let link = format!("http://127.0.0.1:{port}/heron-notes?key=secret");

        let error = fetch_url(&link, &options).await.expect_err("refused");

        let logged = format!("{error}: {:?}", std::error::Error::source(&error));
        assert!(matches!(error, FetchError::Transport(_)), "{error}");
        assert!(
            !logged.contains("heron") && !logged.contains("secret"),
            "{logged}"
        );
    }
}
