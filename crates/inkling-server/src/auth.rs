//! Authorization-header parsing for local web and desktop clients.

/// Maximum byte length accepted for an HTTP `Authorization` header value.
const MAX_AUTH_HEADER_BYTES: usize = 512;
/// Maximum byte length accepted for a bearer token.
const MAX_BEARER_TOKEN_BYTES: usize = 256;

/// Extracts the token slice from an HTTP `Authorization: Bearer <token>` header without allocating.
///
/// Matches the `Bearer` scheme ASCII case-insensitively and rejects missing schemes, empty tokens,
/// oversized values, control characters, and tokens containing whitespace.
#[must_use]
pub(crate) fn extract_bearer_token(auth_header: &str) -> Option<&str> {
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
    is_valid_bearer_token_syntax(token).then_some(token)
}

fn is_valid_bearer_token_syntax(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= MAX_BEARER_TOKEN_BYTES
        && token.bytes().all(|b| b.is_ascii_graphic())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_bearer_tokens_without_allocating() {
        assert_eq!(extract_bearer_token("Bearer tok123"), Some("tok123"));
        assert_eq!(extract_bearer_token("  bearer   tok123  "), Some("tok123"));
        assert_eq!(extract_bearer_token("BEARER\ttok123"), Some("tok123"));
    }

    #[test]
    fn rejects_missing_malformed_and_oversized_bearer_tokens() {
        assert_eq!(extract_bearer_token("Basic abc"), None);
        assert_eq!(extract_bearer_token("Bearer "), None);
        assert_eq!(extract_bearer_token("Bearer tok extra"), None);
        assert_eq!(extract_bearer_token("BearerX tok"), None);
        assert_eq!(extract_bearer_token("Bearer tok\0"), None);

        let oversized_token = format!("Bearer {}", "a".repeat(MAX_BEARER_TOKEN_BYTES + 1));
        assert_eq!(extract_bearer_token(&oversized_token), None);
        let oversized_header = format!("Bearer {}", "a".repeat(MAX_AUTH_HEADER_BYTES));
        assert_eq!(extract_bearer_token(&oversized_header), None);
    }
}
