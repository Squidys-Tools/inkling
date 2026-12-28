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
    let same_https = resolve_redirect_target(&https_base, "https://cdn.example.com/next", false)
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

#[test]
fn validates_redirect_hops_against_url_guard_and_strips_cross_origin_secrets() {
    let base = Url::parse("https://public.example.com/start").expect("base");
    for blocked in [
        "http://169.254.169.254/latest/meta-data/",
        "https://[::ffff:127.0.0.1]/admin",
        "https://metadata.google.internal/computeMetadata/v1/",
        "https://internal.local/secret",
        "https://user:pass@other.example.com/leak",
    ] {
        assert!(
            resolve_redirect_target(&base, blocked, false).is_err(),
            "expected url_guard rejection on redirect to {blocked}"
        );
    }

    let same = Url::parse("https://public.example.com:443/next").expect("same");
    let cross_host = Url::parse("https://other.example.com/next").expect("cross host");
    let cross_port = Url::parse("https://public.example.com:8443/next").expect("cross port");
    assert!(is_same_origin(&base, &same));
    assert!(!is_same_origin(&base, &cross_host));
    assert!(!is_same_origin(&base, &cross_port));

    let mut headers = HeaderMap::new();
    headers.insert(AUTHORIZATION, HeaderValue::from_static("Bearer secret"));
    headers.insert(COOKIE, HeaderValue::from_static("sid=123"));
    headers.insert(PROXY_AUTHORIZATION, HeaderValue::from_static("Basic abc"));
    headers.insert(
        HeaderName::from_static("x-api-key"),
        HeaderValue::from_static("k-1"),
    );
    headers.insert(
        reqwest::header::ACCEPT,
        HeaderValue::from_static("text/html"),
    );

    strip_sensitive_headers_on_cross_origin(&base, &same, &mut headers);
    assert!(headers.contains_key(AUTHORIZATION));
    assert!(headers.contains_key(COOKIE));

    strip_sensitive_headers_on_cross_origin(&base, &cross_host, &mut headers);
    assert!(!headers.contains_key(AUTHORIZATION));
    assert!(!headers.contains_key(PROXY_AUTHORIZATION));
    assert!(!headers.contains_key(COOKIE));
    assert!(!headers.contains_key("x-api-key"));
    assert!(headers.contains_key(reqwest::header::ACCEPT));
}

#[tokio::test]
async fn strips_authorization_and_cookie_headers_across_origin_redirect() {
    let origin_b = TcpListener::bind("127.0.0.1:0").await.expect("bind b");
    let addr_b = origin_b.local_addr().expect("addr b");
    let (tx, rx) = tokio::sync::oneshot::channel::<String>();
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = origin_b.accept().await {
            let mut buf = [0_u8; 2048];
            let n = sock.read(&mut buf).await.unwrap_or(0);
            let req_text = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
            let _ = tx.send(req_text);
            let resp = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
            let _ = sock.write_all(resp.as_bytes()).await;
        }
    });

    let origin_a = TcpListener::bind("127.0.0.1:0").await.expect("bind a");
    let addr_a = origin_a.local_addr().expect("addr a");
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = origin_a.accept().await {
            let mut buf = [0_u8; 2048];
            let _ = sock.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 302 Found\r\nLocation: http://{addr_b}/target\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        }
    });

    let fetcher = SafeFetcher::new(FetchOptions {
        allow_private_ips: true,
        ..Default::default()
    })
    .with_header(AUTHORIZATION, HeaderValue::from_static("Bearer topsecret"))
    .with_header(COOKIE, HeaderValue::from_static("session=abc"))
    .with_header(
        reqwest::header::ACCEPT,
        HeaderValue::from_static("text/plain"),
    );

    let doc = fetcher
        .fetch(&format!("http://{addr_a}/start"))
        .await
        .expect("cross-origin fetch");
    assert_eq!(doc.text_lossy(), "ok");

    let received_at_b = rx.await.expect("origin b request");
    assert!(
        !received_at_b.contains("authorization:"),
        "Authorization leaked to cross-origin target: {received_at_b}"
    );
    assert!(
        !received_at_b.contains("cookie:"),
        "Cookie leaked to cross-origin target: {received_at_b}"
    );
    assert!(
        received_at_b.contains("accept: text/plain"),
        "non-sensitive Accept header should remain"
    );
}

#[test]
fn validates_content_type_allowlist_exact_and_wildcard_rules() {
    assert!(
        validate_content_type_allowlist(
            Some("Text/HTML; charset=UTF-8"),
            &["text/html", "application/xhtml+xml"]
        )
        .is_ok()
    );
    assert!(validate_content_type_allowlist(Some("image/webp"), &["image/*"]).is_ok());
    assert!(validate_content_type_allowlist(None, &[]).is_ok());

    assert!(matches!(
        validate_content_type_allowlist(Some("application/javascript"), &["text/html"]),
        Err(FetchError::DisallowedContentType { actual: Some(ref ct) })
            if ct == "application/javascript"
    ));
    assert!(matches!(
        validate_content_type_allowlist(
            Some("image/svg+xml"),
            &["image/png", "image/jpeg", "image/webp"]
        ),
        Err(FetchError::DisallowedContentType { actual: Some(ref ct) })
            if ct == "image/svg+xml"
    ));
    assert!(matches!(
        validate_content_type_allowlist(None, &["text/html"]),
        Err(FetchError::DisallowedContentType { actual: None })
    ));
}

#[tokio::test]
async fn safe_fetcher_enforces_chunked_byte_cap_and_content_type_allowlist() {
    // 1. Chunked response with no Content-Length exceeding max_bytes must fail cleanly.
    let chunked_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let chunked_addr = chunked_listener.local_addr().expect("addr");
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = chunked_listener.accept().await {
            let mut buf = [0_u8; 512];
            let _ = sock.read(&mut buf).await;
            let chunk = "A".repeat(40);
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n28\r\n{chunk}\r\n28\r\n{chunk}\r\n0\r\n\r\n"
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        }
    });

    let capped = SafeFetcher::new(FetchOptions {
        allow_private_ips: true,
        ..Default::default()
    })
    .with_max_bytes(50);
    let err = capped
        .fetch(&format!("http://{chunked_addr}/stream"))
        .await
        .expect_err("must reject oversized chunked body");
    assert!(matches!(err, FetchError::ResponseTooLarge { limit: 50 }));

    // 2. Disallowed Content-Type is rejected cleanly before accepting response.
    let ct_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let ct_addr = ct_listener.local_addr().expect("addr");
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = ct_listener.accept().await {
            let mut buf = [0_u8; 512];
            let _ = sock.read(&mut buf).await;
            let resp = "HTTP/1.1 200 OK\r\nContent-Type: application/javascript\r\nContent-Length: 10\r\nConnection: close\r\n\r\nalert(1);//";
            let _ = sock.write_all(resp.as_bytes()).await;
        }
    });

    let restricted = SafeFetcher::new(FetchOptions {
        allow_private_ips: true,
        ..Default::default()
    })
    .with_allowed_content_types(vec!["text/html".to_owned(), "image/png".to_owned()]);
    let ct_err = restricted
        .fetch(&format!("http://{ct_addr}/script.js"))
        .await
        .expect_err("must reject disallowed content type");
    assert!(matches!(
        ct_err,
        FetchError::DisallowedContentType { actual: Some(ref ct) }
            if ct == "application/javascript"
    ));
}
