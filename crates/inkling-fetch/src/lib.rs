//! SSRF-hardened async HTTP fetcher with DNS IP validation, bounded redirect
//! walking, streaming response size caps, and strict timeouts.

use inkling_core::{UrlError, is_safe_fetch_ip, parse_safe_http_url};
use reqwest::header::{CONTENT_TYPE, LOCATION};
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
    #[error("blocked unsafe url: {0}")]
    UnsafeUrl(#[from] UrlError),
    #[error("dns resolution returned blocked or private ip address")]
    BlockedIp,
    #[error("too many redirects (limit {MAX_REDIRECTS})")]
    TooManyRedirects,
    #[error("blocked redirect scheme downgrade from `{from}` to `{to}`")]
    SchemeDowngrade { from: String, to: String },
    #[error("response body exceeded limit of {limit} bytes")]
    ResponseTooLarge { limit: usize },
    #[error("http status {status}")]
    HttpStatus { status: u16 },
    #[error("network error: {0}")]
    Transport(#[from] reqwest::Error),
    #[error("dns error: {0}")]
    Dns(#[from] std::io::Error),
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

/// Configurable SSRF-hardened async HTTP fetcher that enforces URL validation,
/// DNS IP pinning, scheme-downgrade protection, and response size caps.
#[derive(Debug, Clone, Default)]
pub struct SafeFetcher {
    options: FetchOptions,
}

impl SafeFetcher {
    /// Creates a new [`SafeFetcher`] with the given [`FetchOptions`].
    #[must_use]
    pub fn new(options: FetchOptions) -> Self {
        Self { options }
    }

    /// Returns a reference to the configured [`FetchOptions`].
    #[must_use]
    pub fn options(&self) -> &FetchOptions {
        &self.options
    }

    /// Fetches `raw_url` under all configured security controls.
    pub async fn fetch(&self, raw_url: &str) -> Result<FetchedDocument, FetchError> {
        fetch_url(raw_url, &self.options).await
    }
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
    let mut current = validate_http_url(raw_url, options.allow_private_ips)?;

    for hop in 0..=MAX_REDIRECTS {
        let addrs = resolve_and_validate_host(&current, options.allow_private_ips).await?;
        let host = current
            .host_str()
            .ok_or_else(|| FetchError::UnsafeUrl(UrlError::Invalid("missing host".to_owned())))?;

        // Pin DNS resolution to the already-validated IP addresses to prevent DNS rebinding.
        let client = build_pinned_client(host, &addrs, options)?;

        let mut resp = client.get(current.clone()).send().await?;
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
            current = resolve_redirect_target(&current, loc, options.allow_private_ips)?;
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
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn blocks_private_and_loopback_urls_by_default() {
        let opts = FetchOptions::default();
        assert!(matches!(
            fetch_url("http://127.0.0.1:8080/secret", &opts).await,
            Err(FetchError::UnsafeUrl(_))
        ));
        assert!(matches!(
            fetch_url("http://169.254.169.254/latest/meta-data/", &opts).await,
            Err(FetchError::UnsafeUrl(_))
        ));
        assert!(matches!(
            fetch_url("file:///etc/passwd", &opts).await,
            Err(FetchError::UnsafeUrl(_))
        ));
    }

    #[tokio::test]
    async fn enforces_max_bytes_limit_on_streaming_response() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0_u8; 512];
                let _ = sock.read(&mut buf).await;
                let body = "x".repeat(256);
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });

        let opts = FetchOptions {
            max_bytes: 64,
            allow_private_ips: true,
            ..Default::default()
        };
        let err = fetch_url(&format!("http://{addr}/big"), &opts)
            .await
            .expect_err("must reject oversized body");
        assert!(matches!(err, FetchError::ResponseTooLarge { limit: 64 }));
    }

    #[tokio::test]
    async fn follows_safe_redirect_and_returns_body() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            for idx in 0..2 {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut buf = [0_u8; 512];
                    let _ = sock.read(&mut buf).await;
                    let resp = if idx == 0 {
                        format!(
                            "HTTP/1.1 302 Found\r\nLocation: http://{addr}/final\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        )
                    } else {
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 12\r\nConnection: close\r\n\r\n<h1>Hi!</h1>".to_owned()
                    };
                    let _ = sock.write_all(resp.as_bytes()).await;
                }
            }
        });

        let opts = FetchOptions {
            allow_private_ips: true,
            ..Default::default()
        };
        let doc = fetch_url(&format!("http://{addr}/start"), &opts)
            .await
            .expect("fetch");
        assert_eq!(doc.status, 200);
        assert!(doc.final_url.ends_with("/final"));
        assert_eq!(doc.text_lossy(), "<h1>Hi!</h1>");
    }

    #[tokio::test]
    async fn rejects_invalid_redirect_targets_and_enforces_max_redirect_depth() {
        let base = Url::parse("https://example.com/start").expect("base");
        assert!(matches!(
            resolve_redirect_target(&base, "", true),
            Err(FetchError::UnsafeUrl(UrlError::Invalid(_)))
        ));
        assert!(matches!(
            resolve_redirect_target(&base, "file:///etc/passwd", true),
            Err(FetchError::UnsafeUrl(UrlError::UnsupportedScheme(_)))
        ));
        assert!(matches!(
            resolve_redirect_target(&base, "javascript:alert(1)", true),
            Err(FetchError::UnsafeUrl(UrlError::UnsupportedScheme(_)))
        ));
        assert!(matches!(
            resolve_redirect_target(&base, "http://127.0.0.1/secret", false),
            Err(FetchError::UnsafeUrl(UrlError::BlockedHost(_)))
        ));

        // Exceeding MAX_REDIRECTS must return TooManyRedirects cleanly.
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            for step in 0..=(MAX_REDIRECTS + 1) {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut buf = [0_u8; 512];
                    let _ = sock.read(&mut buf).await;
                    let resp = format!(
                        "HTTP/1.1 302 Found
Location: http://{addr}/hop/{step}
Content-Length: 0
Connection: close

"
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                }
            }
        });

        let opts = FetchOptions {
            allow_private_ips: true,
            ..Default::default()
        };
        let err = fetch_url(&format!("http://{addr}/loop"), &opts)
            .await
            .expect_err("must reject excess redirects");
        assert!(matches!(err, FetchError::TooManyRedirects));
    }

    #[tokio::test]
    async fn strips_charset_parameters_when_parsing_content_type() {
        assert_eq!(
            parse_content_type("text/html; charset=utf-8").as_deref(),
            Some("text/html")
        );
        assert_eq!(
            parse_content_type("  Application/JSON ; charset=\"UTF-8\" ").as_deref(),
            Some("application/json")
        );
        assert_eq!(parse_content_type("  ; charset=utf-8"), None);

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0_u8; 512];
                let _ = sock.read(&mut buf).await;
                let resp = "HTTP/1.1 200 OK
Content-Type: Text/HTML; charset=UTF-8
Content-Length: 2
Connection: close

ok";
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });

        let opts = FetchOptions {
            allow_private_ips: true,
            ..Default::default()
        };
        let doc = fetch_url(&format!("http://{addr}/page"), &opts)
            .await
            .expect("fetch");
        assert_eq!(doc.content_type.as_deref(), Some("text/html"));
    }

    #[test]
    fn builds_tuned_pinned_client_with_pool_and_keepalive_defaults() {
        let addr: SocketAddr = "127.0.0.1:8080".parse().expect("addr");
        let opts = FetchOptions {
            timeout: Duration::from_secs(20),
            ..Default::default()
        };
        assert!(build_pinned_client("example.com", &[addr], &opts).is_ok());
        assert_eq!(DEFAULT_POOL_IDLE_TIMEOUT, Duration::from_secs(60));
        assert_eq!(DEFAULT_TCP_KEEPALIVE, Duration::from_secs(30));
    }

    #[test]
    fn caps_initial_body_preallocation_by_max_bytes_and_ceiling() {
        assert_eq!(initial_body_capacity(None, MAX_HTML_BYTES), 0);
        assert_eq!(initial_body_capacity(Some(4096), MAX_HTML_BYTES), 4096);
        assert_eq!(initial_body_capacity(Some(10_000), 1024), 1024);
        assert_eq!(
            initial_body_capacity(Some(u64::MAX), MAX_MEDIA_BYTES),
            MAX_INITIAL_BODY_PREALLOC_BYTES
        );
    }

    #[test]
    fn parses_and_matches_content_type_slices_without_allocating() {
        assert_eq!(
            parse_content_type_slice("text/html; charset=utf-8"),
            Some("text/html")
        );
        assert_eq!(
            parse_content_type_slice("  Image/WebP  "),
            Some("Image/WebP")
        );
        assert_eq!(parse_content_type_slice(" ; charset=utf-8"), None);
        assert!(content_type_is("Text/HTML; charset=UTF-8", "text/html"));
        assert!(!content_type_is("application/json", "text/html"));
    }

    #[test]
    fn blocks_https_to_http_redirect_scheme_downgrade() {
        let https_base = Url::parse("https://example.com/secure").expect("base");
        let downgrade = resolve_redirect_target(&https_base, "http://example.com/plain", false);
        assert!(matches!(
            downgrade,
            Err(FetchError::SchemeDowngrade { ref from, ref to })
                if from == "https" && to == "http"
        ));
        assert!(matches!(
            resolve_redirect_target(&https_base, "http://127.0.0.1/plain", true),
            Err(FetchError::SchemeDowngrade { .. })
        ));

        // HTTPS -> HTTPS and HTTP -> HTTPS upgrades remain permitted.
        let same_https =
            resolve_redirect_target(&https_base, "https://cdn.example.com/next", false)
                .expect("https->https allowed");
        assert_eq!(same_https.scheme(), "https");

        let plain_base = Url::parse("http://example.com/start").expect("http base");
        let upgraded = resolve_redirect_target(&plain_base, "https://example.com/secure", false)
            .expect("http->https allowed");
        assert_eq!(upgraded.scheme(), "https");
        assert!(!is_scheme_downgrade(&plain_base, &upgraded));
    }

    #[tokio::test]
    async fn safe_fetcher_fetches_valid_local_document() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0_u8; 512];
                let _ = sock.read(&mut buf).await;
                let resp = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello";
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });
        let fetcher = SafeFetcher::new(FetchOptions {
            allow_private_ips: true,
            ..Default::default()
        });
        let doc = fetcher
            .fetch(&format!("http://{addr}/hello"))
            .await
            .expect("fetch");
        assert_eq!(doc.text_lossy(), "hello");
    }
}
