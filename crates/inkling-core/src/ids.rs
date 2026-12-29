#[cfg(not(target_arch = "wasm32"))]
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

const ALPHANUMERIC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

/// Generates a time-ordered `UUIDv7` string identifier.
pub fn new_id() -> String {
    Uuid::now_v7().to_string()
}

/// Returns current wall-clock Unix epoch timestamp in milliseconds.
pub fn now_millis() -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        #[allow(clippy::cast_possible_truncation)]
        {
            js_sys::Date::now() as i64
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        i64::try_from(millis).unwrap_or(i64::MAX)
    }
}

/// Generates a cryptographically secure alphanumeric token of `len` characters
/// using rejection sampling to avoid modulo bias.
pub fn random_alphanumeric_token(len: usize) -> Result<String, getrandom::Error> {
    let mut out = String::with_capacity(len);
    let mut buf = [0u8; 64];
    // Largest multiple of 62 <= 256 is 248.
    let limit = 248u8;
    while out.len() < len {
        getrandom::fill(&mut buf)?;
        for byte in buf {
            if byte < limit {
                let ch = ALPHANUMERIC[(byte as usize) % ALPHANUMERIC.len()] as char;
                out.push(ch);
                if out.len() == len {
                    break;
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_non_empty() {
        let a = new_id();
        let b = new_id();
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
    }

    #[test]
    fn token_has_exact_length_and_alphanumeric_charset() {
        let token = random_alphanumeric_token(48).expect("token");
        assert_eq!(token.len(), 48);
        assert!(token.bytes().all(|b| b.is_ascii_alphanumeric()));
    }
}
