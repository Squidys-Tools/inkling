use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const RATE_LIMIT_MAX: usize = 60;
const RATE_LIMIT_WINDOW: Duration = Duration::from_millis(60_000);

pub fn extension_origin(origin: Option<&str>) -> bool {
    let Some(trimmed) = origin.map(str::trim) else {
        return false;
    };
    for scheme in ["chrome-extension", "moz-extension", "safari-web-extension"] {
        let prefix = format!("{scheme}://");
        if let Some(host) = trimmed.strip_prefix(&prefix) {
            return !host.is_empty()
                && host
                    .chars()
                    .all(|char| char.is_ascii_alphanumeric() || matches!(char, '.' | '_' | '-'));
        }
    }
    false
}

pub fn origin_allowed(origin: Option<&str>) -> bool {
    let trimmed = origin.map(str::trim);
    match trimmed {
        None | Some("") | Some("null") => true,
        Some(value) => {
            value == "app://local"
                || value.starts_with("inkling://")
                || extension_origin(Some(value))
        }
    }
}

pub fn host_allowed(host: Option<&str>, port: u16) -> bool {
    let expected = format!("127.0.0.1:{port}");
    host == Some(expected.as_str())
}

pub fn bearer_token(authorization: Option<&str>) -> Option<&str> {
    let value = authorization?;
    value
        .strip_prefix("Bearer ")
        .filter(|token| !token.is_empty())
}

pub fn tokens_equal(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    if left.len() != right.len() {
        return false;
    }
    left.iter()
        .zip(right)
        .fold(0u8, |different, (left, right)| different | (left ^ right))
        == 0
}

pub fn token_file_looks_valid(value: &str) -> bool {
    let token = value.trim();
    (32..=128).contains(&token.len()) && token.chars().all(|char| char.is_ascii_alphanumeric())
}

pub struct RateLimiter {
    requests: Mutex<VecDeque<Instant>>,
}

impl RateLimiter {
    pub fn new() -> Self {
        Self {
            requests: Mutex::new(VecDeque::new()),
        }
    }

    pub fn allow(&self) -> bool {
        self.allow_at(Instant::now())
    }

    fn allow_at(&self, now: Instant) -> bool {
        let mut requests = self
            .requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        while requests
            .front()
            .is_some_and(|oldest| now.duration_since(*oldest) >= RATE_LIMIT_WINDOW)
        {
            requests.pop_front();
        }
        if requests.len() >= RATE_LIMIT_MAX {
            return false;
        }
        requests.push_back(now);
        true
    }
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

pub fn cors_headers(origin: Option<&str>) -> Vec<(String, String)> {
    let mut headers = vec![("Vary".to_string(), "Origin".to_string())];
    if let Some(trimmed) = origin
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "null")
    {
        if origin_allowed(Some(trimmed)) {
            headers.push((
                "Access-Control-Allow-Origin".to_string(),
                trimmed.to_string(),
            ));
        }
    }
    headers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearer_tokens_require_the_exact_value() {
        assert_eq!(bearer_token(Some("Bearer abc123")), Some("abc123"));
        assert!(tokens_equal("abc123", "abc123"));
        assert!(!tokens_equal("abc123", "abc124"));
        assert!(!tokens_equal("abc123", "abc1234"));
        assert_eq!(bearer_token(Some("Basic abc")), None);
        assert_eq!(bearer_token(None), None);
    }

    #[test]
    fn only_extension_null_and_electron_origins_pass() {
        for allowed in [
            None,
            Some(""),
            Some("null"),
            Some("chrome-extension://abcdef"),
            Some("moz-extension://1234-uuid"),
            Some("safari-web-extension://com.example.clip"),
            Some("app://local"),
            Some("inkling://capture?url=https://example.com"),
        ] {
            assert!(origin_allowed(allowed), "{allowed:?}");
        }
        for denied in [
            Some("https://example.com"),
            Some("http://localhost:3000"),
            Some("http://127.0.0.1:1420"),
            Some("file://"),
            Some("nullified"),
            Some("chrome-extension-fake://x"),
            Some("chrome-extension://abc/path"),
        ] {
            assert!(!origin_allowed(denied), "{denied:?}");
        }
    }

    #[test]
    fn pairing_style_extension_origins_do_not_include_null() {
        assert!(extension_origin(Some("chrome-extension://abcdef")));
        for denied in [
            None,
            Some("null"),
            Some("app://local"),
            Some("https://example.com"),
        ] {
            assert!(!extension_origin(denied), "{denied:?}");
        }
    }

    #[test]
    fn the_host_must_be_the_loopback_address_the_receiver_listens_on() {
        assert!(host_allowed(Some("127.0.0.1:47872"), 47872));
        for denied in [
            None,
            Some("localhost:47872"),
            Some("rebound.example:47872"),
            Some("127.0.0.1:1"),
        ] {
            assert!(!host_allowed(denied, 47872), "{denied:?}");
        }
    }

    #[test]
    fn the_rate_limit_allows_60_requests_a_minute() {
        let start = Instant::now();
        let limiter = RateLimiter::new();
        for _ in 0..60 {
            assert!(limiter.allow_at(start));
        }
        assert!(!limiter.allow_at(start));
        assert!(limiter.allow_at(start + RATE_LIMIT_WINDOW));
    }
}
