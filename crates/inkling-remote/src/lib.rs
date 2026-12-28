//! Paired web/remote access token controller, constant-time bearer verifier,
//! and desktop-only RPC boundary enforcement.

use inkling_core::{SlidingWindowLimiter, random_alphanumeric_token};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;
use subtle::ConstantTimeEq;
use tokio::sync::RwLock;

/// Token length (32 alphanumeric chars ≈ 190 bits of entropy).
pub const PAIRING_TOKEN_LEN: usize = 32;
/// Maximum byte length accepted for a bearer or pairing token.
pub const MAX_BEARER_TOKEN_BYTES: usize = 256;
/// Maximum byte length accepted for an HTTP `Authorization` header value.
pub const MAX_AUTH_HEADER_BYTES: usize = 512;
/// Default maximum pairing-token exchange attempts allowed within [`PAIRING_RATE_LIMIT_WINDOW`].
pub const PAIRING_MAX_ATTEMPTS_PER_WINDOW: usize = 10;
/// Default sliding window duration for remote pairing-token verification rate limiting.
pub const PAIRING_RATE_LIMIT_WINDOW: Duration = Duration::from_secs(60);

/// `ConnectRPC` method suffixes that paired remote browsers are strictly forbidden from calling.
pub const DESKTOP_ONLY_METHODS: &[&str] = &[
    "SaveScreenshot",
    "WaitForIdleJobs",
    "ExportLibrary",
    "ImportLibrary",
    "GetWebAccess",
    "SetWebAccess",
    "ResetWebAccess",
    "GetAgentAccess",
    "SetAgentAccess",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteAccessState {
    pub web_enabled: bool,
    pub remote_enabled: bool,
    pub signaling_url: Option<String>,
    pub pairing_url: Option<String>,
    pub error: Option<String>,
}

/// Manages pairing tokens and active paired browser sessions in memory with constant-time checks.
#[derive(Debug, Clone)]
pub struct RemoteAccessController {
    inner: Arc<RwLock<Inner>>,
}

#[derive(Debug)]
struct Inner {
    web_enabled: bool,
    remote_enabled: bool,
    base_url: String,
    signaling_url: Option<String>,
    pairing_token: String,
    active_sessions: HashSet<String>,
    pairing_limiter: SlidingWindowLimiter,
}

impl RemoteAccessController {
    #[must_use]
    pub fn new(base_url: impl Into<String>) -> Self {
        Self::with_pairing_rate_limit(
            base_url,
            PAIRING_MAX_ATTEMPTS_PER_WINDOW,
            PAIRING_RATE_LIMIT_WINDOW,
        )
    }

    /// Creates a [`RemoteAccessController`] with an explicit sliding-window rate limit
    /// enforced on pairing-token exchange attempts.
    #[must_use]
    pub fn with_pairing_rate_limit(
        base_url: impl Into<String>,
        max_attempts: usize,
        window: Duration,
    ) -> Self {
        Self {
            inner: Arc::new(RwLock::new(Inner {
                web_enabled: false,
                remote_enabled: false,
                base_url: base_url.into(),
                signaling_url: None,
                pairing_token: random_alphanumeric_token(PAIRING_TOKEN_LEN).expect("OS CSPRNG"),
                active_sessions: HashSet::new(),
                pairing_limiter: SlidingWindowLimiter::new(max_attempts, window),
            })),
        }
    }

    pub async fn state(&self) -> RemoteAccessState {
        let g = self.inner.read().await;
        let pairing_url = g.web_enabled.then(|| {
            const FRAGMENT: &str = "/#pair=";
            let base = g.base_url.trim_end_matches('/');
            let mut url =
                String::with_capacity(base.len() + FRAGMENT.len() + g.pairing_token.len());
            url.push_str(base);
            url.push_str(FRAGMENT);
            url.push_str(&g.pairing_token);
            url
        });
        RemoteAccessState {
            web_enabled: g.web_enabled,
            remote_enabled: g.remote_enabled,
            signaling_url: g.signaling_url.clone(),
            pairing_url,
            error: None,
        }
    }

    pub async fn set_web_enabled(&self, enabled: bool) -> RemoteAccessState {
        {
            let mut g = self.inner.write().await;
            g.web_enabled = enabled;
            if !enabled {
                g.remote_enabled = false;
                clear_session_set(&mut g.active_sessions);
            }
        }
        self.state().await
    }

    pub async fn set_remote(
        &self,
        enabled: bool,
        signaling_url: Option<String>,
    ) -> RemoteAccessState {
        {
            let mut g = self.inner.write().await;
            g.remote_enabled = enabled;
            g.signaling_url = signaling_url;
            if enabled {
                g.web_enabled = true;
            }
        }
        self.state().await
    }

    /// Rotates the pairing token to a guaranteed fresh value and immediately revokes
    /// every previously paired browser session.
    pub async fn reset_pairing(&self) -> RemoteAccessState {
        {
            let mut g = self.inner.write().await;
            let mut next = random_alphanumeric_token(PAIRING_TOKEN_LEN).expect("OS CSPRNG");
            while verify_bearer_token(&g.pairing_token, &next) {
                next = random_alphanumeric_token(PAIRING_TOKEN_LEN).expect("OS CSPRNG");
            }
            clear_credential_string(&mut g.pairing_token);
            g.pairing_token = next;
            clear_session_set(&mut g.active_sessions);
        }
        self.state().await
    }

    /// Returns the number of currently active paired sessions.
    pub async fn active_session_count(&self) -> usize {
        self.inner.read().await.active_sessions.len()
    }

    /// Exchanges a valid pairing token for a fresh session token using sliding-window
    /// rate limiting and constant-time comparison.
    pub async fn exchange_pairing_token(&self, candidate: &str) -> Option<String> {
        let mut g = self.inner.write().await;
        if !g.pairing_limiter.allow() {
            return None;
        }
        if !g.web_enabled || !verify_bearer_token(&g.pairing_token, candidate) {
            return None;
        }
        let session = random_alphanumeric_token(PAIRING_TOKEN_LEN).expect("OS CSPRNG");
        g.active_sessions.insert(session.clone());
        Some(session)
    }

    /// Exchanges a valid pairing token for a fresh session token while enforcing per-client
    /// sliding-window rate limiting and constant-time comparison.
    pub async fn exchange_pairing_token_for_client(
        &self,
        client_key: &str,
        candidate: &str,
    ) -> Option<String> {
        let mut g = self.inner.write().await;
        if !g.pairing_limiter.allow_key(client_key) {
            return None;
        }
        if !g.web_enabled || !verify_bearer_token(&g.pairing_token, candidate) {
            return None;
        }
        let session = random_alphanumeric_token(PAIRING_TOKEN_LEN).expect("OS CSPRNG");
        g.active_sessions.insert(session.clone());
        Some(session)
    }

    /// Verifies a session token in constant time across active sessions.
    pub async fn verify_session(&self, candidate: &str) -> bool {
        if candidate.is_empty() {
            return false;
        }
        let g = self.inner.read().await;
        if !g.web_enabled {
            return false;
        }
        let mut matched = subtle::Choice::from(0_u8);
        for session in &g.active_sessions {
            matched |= constant_time_choice(session.as_bytes(), candidate.as_bytes());
        }
        bool::from(matched)
    }

    /// Parses an HTTP `Authorization: Bearer <token>` header without allocating and verifies
    /// the extracted session token in constant time.
    pub async fn verify_authorization_session(&self, auth_header: &str) -> bool {
        let Some(token) = extract_bearer_token(auth_header) else {
            return false;
        };
        self.verify_session(token).await
    }
}

/// Returns true if a `ConnectRPC` procedure path is restricted to local desktop callers only.
#[must_use]
pub fn is_desktop_only_procedure(path: &str) -> bool {
    let method = path.rsplit('/').next().unwrap_or(path);
    DESKTOP_ONLY_METHODS.contains(&method)
}

/// Extracts the token slice from an HTTP `Authorization: Bearer <token>` header without allocating.
///
/// Matches the `Bearer` scheme ASCII case-insensitively and rejects missing schemes, empty tokens,
/// or tokens containing internal ASCII whitespace.
/// Validates that a bearer token is non-empty, within [`MAX_BEARER_TOKEN_BYTES`],
/// and consists solely of printable non-whitespace ASCII bytes (no control characters).
#[must_use]
pub fn is_valid_bearer_token_syntax(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= MAX_BEARER_TOKEN_BYTES
        && token.bytes().all(|b| b.is_ascii_graphic())
}

/// Overwrites and clears a temporary credential byte buffer before deallocation.
pub fn clear_credential_buffer(buf: &mut Vec<u8>) {
    buf.fill(0);
    std::hint::black_box(&*buf);
    buf.clear();
}

/// Overwrites and clears a temporary credential string buffer before deallocation.
pub fn clear_credential_string(secret: &mut String) {
    let mut bytes = std::mem::take(secret).into_bytes();
    clear_credential_buffer(&mut bytes);
}

fn clear_session_set(sessions: &mut HashSet<String>) {
    for mut token in sessions.drain() {
        clear_credential_string(&mut token);
    }
}

#[must_use]
pub fn extract_bearer_token(auth_header: &str) -> Option<&str> {
    if auth_header.len() > MAX_AUTH_HEADER_BYTES {
        return None;
    }
    let trimmed = auth_header.trim();
    let rest = if let Some(rest) = trimmed.strip_prefix("Bearer ") {
        rest
    } else if trimmed
        .get(..6)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("bearer"))
    {
        let tail = &trimmed[6..];
        let first = tail.as_bytes().first()?;
        if !first.is_ascii_whitespace() {
            return None;
        }
        tail
    } else {
        return None;
    };
    let token = rest.trim();
    if !is_valid_bearer_token_syntax(token) {
        return None;
    }
    Some(token)
}

/// Verifies an `Authorization: Bearer <token>` header against `expected` in constant time
/// without allocating.
#[must_use]
pub fn verify_authorization_header(expected: &str, auth_header: &str) -> bool {
    extract_bearer_token(auth_header).is_some_and(|tok| verify_bearer_token(expected, tok))
}

/// Compares two bearer tokens in constant time, rejecting empty, oversized,
/// control-character, and length-mismatched inputs.
#[must_use]
pub fn verify_bearer_token(expected: &str, candidate: &str) -> bool {
    if !is_valid_bearer_token_syntax(expected) || !is_valid_bearer_token_syntax(candidate) {
        return false;
    }
    bool::from(constant_time_choice(
        expected.as_bytes(),
        candidate.as_bytes(),
    ))
}

fn constant_time_choice(a: &[u8], b: &[u8]) -> subtle::Choice {
    if a.is_empty() || b.is_empty() || a.len() != b.len() {
        return subtle::Choice::from(0_u8);
    }
    a.ct_eq(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn pairing_exchange_verification_and_reset_revoke_sessions() {
        let ctrl = RemoteAccessController::new("http://127.0.0.1:41930");
        let st = ctrl.set_web_enabled(true).await;
        let url = st.pairing_url.expect("pairing url");
        let token = url.split("#pair=").nth(1).expect("token");

        assert!(ctrl.exchange_pairing_token("wrong-token").await.is_none());
        let session = ctrl
            .exchange_pairing_token(token)
            .await
            .expect("valid session");
        assert!(ctrl.verify_session(&session).await);

        let _ = ctrl.reset_pairing().await;
        assert!(!ctrl.verify_session(&session).await);
    }

    #[tokio::test]
    async fn rotating_pairing_token_revokes_all_active_sessions_immediately() {
        let ctrl = RemoteAccessController::new("http://127.0.0.1:41930/");
        let st1 = ctrl.set_web_enabled(true).await;
        let old_token = st1
            .pairing_url
            .expect("pairing url")
            .split("#pair=")
            .nth(1)
            .expect("token")
            .to_owned();

        let session_a = ctrl
            .exchange_pairing_token(&old_token)
            .await
            .expect("session a");
        let session_b = ctrl
            .exchange_pairing_token(&old_token)
            .await
            .expect("session b");
        assert_eq!(ctrl.active_session_count().await, 2);
        assert!(ctrl.verify_session(&session_a).await);
        assert!(ctrl.verify_session(&session_b).await);

        let st2 = ctrl.reset_pairing().await;
        let new_token = st2
            .pairing_url
            .expect("rotated pairing url")
            .split("#pair=")
            .nth(1)
            .expect("rotated token")
            .to_owned();

        assert_ne!(new_token, old_token);
        assert_eq!(ctrl.active_session_count().await, 0);
        assert!(!ctrl.verify_session(&session_a).await);
        assert!(!ctrl.verify_session(&session_b).await);
        assert!(ctrl.exchange_pairing_token(&old_token).await.is_none());

        let session_c = ctrl
            .exchange_pairing_token(&new_token)
            .await
            .expect("session c");
        assert_eq!(ctrl.active_session_count().await, 1);
        assert!(ctrl.verify_session(&session_c).await);
    }

    #[tokio::test]
    async fn constant_time_bearer_check_rejects_empty_and_length_mismatched_tokens() {
        assert!(!verify_bearer_token("", ""));
        assert!(!verify_bearer_token("secret-token", ""));
        assert!(!verify_bearer_token("", "secret-token"));
        assert!(!verify_bearer_token("secret-token", "secret-toke"));
        assert!(!verify_bearer_token("secret-token", "secret-tokenX"));
        assert!(!verify_bearer_token("secret-token", "secret-tokem"));
        assert!(verify_bearer_token("secret-token", "secret-token"));

        let ctrl = RemoteAccessController::new("http://127.0.0.1:41930");
        let st = ctrl.set_web_enabled(true).await;
        let token = st
            .pairing_url
            .expect("pairing url")
            .split("#pair=")
            .nth(1)
            .expect("token")
            .to_owned();
        let shorter = &token[..token.len() - 1];
        let longer = format!("{token}x");

        assert!(ctrl.exchange_pairing_token("").await.is_none());
        assert!(ctrl.exchange_pairing_token(shorter).await.is_none());
        assert!(ctrl.exchange_pairing_token(&longer).await.is_none());

        let session = ctrl
            .exchange_pairing_token(&token)
            .await
            .expect("valid session");
        assert!(!ctrl.verify_session("").await);
        assert!(!ctrl.verify_session(&session[..session.len() - 1]).await);
        assert!(!ctrl.verify_session(&format!("{session}z")).await);
        assert!(ctrl.verify_session(&session).await);
    }

    #[test]
    fn identifies_desktop_only_connectrpc_procedures() {
        assert!(is_desktop_only_procedure(
            "/dev.getinkling.v1.LibraryService/ExportLibrary"
        ));
        assert!(is_desktop_only_procedure(
            "/dev.getinkling.v1.LibraryService/ResetWebAccess"
        ));
        assert!(!is_desktop_only_procedure(
            "/dev.getinkling.v1.LibraryService/ListCards"
        ));
    }

    #[tokio::test]
    async fn extracts_and_verifies_authorization_bearer_headers_without_allocating() {
        assert_eq!(extract_bearer_token("Bearer tok123"), Some("tok123"));
        assert_eq!(extract_bearer_token("  bearer   tok123  "), Some("tok123"));
        assert_eq!(extract_bearer_token("BEARER\ttok123"), Some("tok123"));
        assert_eq!(extract_bearer_token("Basic abc"), None);
        assert_eq!(extract_bearer_token("Bearer "), None);
        assert_eq!(extract_bearer_token("Bearer tok extra"), None);
        assert_eq!(extract_bearer_token("BearerX tok"), None);

        assert!(verify_authorization_header("secret-1", "Bearer secret-1"));
        assert!(verify_authorization_header("secret-1", "bearer secret-1"));
        assert!(!verify_authorization_header("secret-1", "Bearer wrong"));

        let ctrl = RemoteAccessController::new("http://127.0.0.1:41930");
        let st = ctrl.set_web_enabled(true).await;
        let token = st
            .pairing_url
            .expect("pairing url")
            .split("#pair=")
            .nth(1)
            .expect("token")
            .to_owned();
        let session = ctrl.exchange_pairing_token(&token).await.expect("session");
        assert!(
            ctrl.verify_authorization_session(&format!("Bearer {session}"))
                .await
        );
        assert!(!ctrl.verify_authorization_session("Basic invalid").await);
    }

    #[test]
    fn rejects_control_char_and_oversized_bearer_tokens_and_clears_buffers() {
        for bad in [
            "tok\0en",
            "tok\ren",
            "tok\nen",
            "tok\x1ben",
            "tok\x7fen",
            "tok en",
            "",
        ] {
            assert!(
                !is_valid_bearer_token_syntax(bad),
                "expected reject for {bad:?}"
            );
            assert!(!verify_bearer_token(bad, bad));
            assert_eq!(extract_bearer_token(&format!("Bearer {bad}")), None);
        }

        let oversized_tok = "a".repeat(MAX_BEARER_TOKEN_BYTES + 1);
        assert!(!is_valid_bearer_token_syntax(&oversized_tok));
        assert!(!verify_bearer_token(&oversized_tok, &oversized_tok));
        assert_eq!(
            extract_bearer_token(&format!("Bearer {oversized_tok}")),
            None
        );

        let oversized_hdr = format!("Bearer {}", " ".repeat(MAX_AUTH_HEADER_BYTES));
        assert_eq!(extract_bearer_token(&oversized_hdr), None);

        let mut buf = b"super-secret-token".to_vec();
        clear_credential_buffer(&mut buf);
        assert_eq!(buf.len(), 0);

        let mut secret = "pairing-secret-123".to_owned();
        clear_credential_string(&mut secret);
        assert_eq!(secret, "");
    }

    #[tokio::test]
    async fn enforces_rate_limiting_and_constant_time_verification_on_pairing_checks() {
        let ctrl = RemoteAccessController::with_pairing_rate_limit(
            "http://127.0.0.1:41930",
            3,
            Duration::from_secs(60),
        );
        let st = ctrl.set_web_enabled(true).await;
        let valid_token = st
            .pairing_url
            .expect("pairing url")
            .split("#pair=")
            .nth(1)
            .expect("token")
            .to_owned();

        // Exhaust the 3-attempt global pairing window with wrong guesses.
        for idx in 0..3 {
            assert!(
                ctrl.exchange_pairing_token(&format!("wrong-guess-{idx}"))
                    .await
                    .is_none()
            );
        }
        // Subsequent attempt with the valid token is throttled until the window expires.
        assert!(ctrl.exchange_pairing_token(&valid_token).await.is_none());

        // Per-client keyed rate limiting isolates an abusive client without blocking others.
        for idx in 0..3 {
            assert!(
                ctrl.exchange_pairing_token_for_client("attacker-ip", &format!("bad-{idx}"))
                    .await
                    .is_none()
            );
        }
        assert!(
            ctrl.exchange_pairing_token_for_client("attacker-ip", &valid_token)
                .await
                .is_none()
        );
        let legit_session = ctrl
            .exchange_pairing_token_for_client("legit-ip", &valid_token)
            .await
            .expect("legit client remains unblocked");
        assert!(ctrl.verify_session(&legit_session).await);
    }
}
