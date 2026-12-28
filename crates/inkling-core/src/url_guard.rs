use std::borrow::Cow;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use thiserror::Error;
use url::Url;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UrlError {
    #[error("invalid URL: {0}")]
    Invalid(String),
    #[error("unsupported URL scheme `{0}`; only http and https are allowed")]
    UnsupportedScheme(String),
    #[error("URL host `{0}` is not reachable from the public internet")]
    BlockedHost(String),
}

/// Parses and validates an external HTTP(S) URL, rejecting loopback, private,
/// link-local, metadata, and non-web schemes (SSRF protection).
///
/// Trailing FQDN dots (e.g. `example.com.` or `localhost.`) are stripped before
/// validation and normalized onto the returned lowercase URL host.
/// Normalizes a URL host by stripping trailing FQDN dots and lowercasing ASCII bytes,
/// returning `Cow::Borrowed` without allocating when already lowercase.
#[must_use]
pub fn normalize_host(host: &str) -> Cow<'_, str> {
    let trimmed = host.trim_end_matches('.');
    if trimmed.bytes().any(|b| b.is_ascii_uppercase()) {
        Cow::Owned(trimmed.to_ascii_lowercase())
    } else {
        Cow::Borrowed(trimmed)
    }
}

pub fn parse_safe_http_url(raw: &str) -> Result<Url, UrlError> {
    let trimmed = raw.trim();
    let mut parsed = Url::parse(trimmed).map_err(|err| UrlError::Invalid(err.to_string()))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => return Err(UrlError::UnsupportedScheme(other.to_owned())),
    }
    let Some(raw_host) = parsed.host_str() else {
        return Err(UrlError::Invalid("missing host".to_owned()));
    };
    let normalized = normalize_host(raw_host);
    if normalized.is_empty() {
        return Err(UrlError::Invalid("empty host".to_owned()));
    }
    if normalized == "localhost"
        || normalized.ends_with(".localhost")
        || normalized.rsplit('.').next() == Some("local")
    {
        return Err(UrlError::BlockedHost(raw_host.to_owned()));
    }
    if let Ok(ip) = normalized
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<IpAddr>()
        && !is_safe_fetch_ip(ip)
    {
        return Err(UrlError::BlockedHost(raw_host.to_owned()));
    }
    if normalized.as_ref() != raw_host {
        let updated = normalized.into_owned();
        parsed
            .set_host(Some(&updated))
            .map_err(|err| UrlError::Invalid(err.to_string()))?;
    }
    Ok(parsed)
}

/// Returns true only for globally routable unicast IP addresses.
pub fn is_safe_fetch_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_safe_ipv4(v4),
        IpAddr::V6(v6) => is_safe_ipv6(v6),
    }
}

fn is_safe_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    let is_cgnat = octets[0] == 100 && (octets[1] & 0b1100_0000) == 64;
    let is_benchmark = octets[0] == 198 && (octets[1] == 18 || octets[1] == 19);
    let is_reserved = octets[0] >= 240;
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        || is_cgnat
        || is_benchmark
        || is_reserved)
}

fn is_safe_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return is_safe_ipv4(mapped);
    }
    let seg0 = ip.segments()[0];
    let is_unique_local = (seg0 & 0xfe00) == 0xfc00;
    let is_link_local = (seg0 & 0xffc0) == 0xfe80;
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || is_unique_local
        || is_link_local)
}

/// Extracts a clean display label (e.g. `example.com`) from a URL string.
pub fn display_source_label(raw: &str) -> Option<String> {
    let parsed = Url::parse(raw).ok()?;
    let normalized = normalize_host(parsed.host_str()?);
    if normalized.is_empty() {
        return None;
    }
    match normalized {
        Cow::Borrowed(host) => Some(host.strip_prefix("www.").unwrap_or(host).to_owned()),
        Cow::Owned(mut host) => {
            if host.starts_with("www.") {
                host.drain(..4);
            }
            Some(host)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_public_https_and_strips_www_label() {
        let url = parse_safe_http_url("https://www.example.com/article").expect("valid");
        assert_eq!(
            display_source_label(url.as_str()).as_deref(),
            Some("example.com")
        );
    }

    #[test]
    fn blocks_ssrf_targets_and_unsafe_schemes() {
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "http://localhost:8080/admin",
            "http://127.0.0.1/secret",
            "http://169.254.169.254/latest/meta-data/",
            "http://10.0.0.1/",
            "http://100.64.0.1/",
            "http://[::1]/",
            "http://[::ffff:127.0.0.1]/",
        ] {
            assert!(
                parse_safe_http_url(bad).is_err(),
                "expected block for {bad}"
            );
        }
    }

    #[test]
    fn normalizes_trailing_dots_preserves_lowercase_and_blocks_fqdn_local_hosts() {
        let url = parse_safe_http_url("https://WWW.Example.COM./Read/Path?x=1").expect("valid");
        assert_eq!(url.host_str(), Some("www.example.com"));
        assert_eq!(url.as_str(), "https://www.example.com/Read/Path?x=1");
        assert_eq!(
            display_source_label("https://WWW.EXAMPLE.COM./article").as_deref(),
            Some("example.com")
        );

        let multi = parse_safe_http_url("https://Sub.Domain.ORG.../").expect("valid");
        assert_eq!(multi.host_str(), Some("sub.domain.org"));

        for blocked in [
            "http://localhost./admin",
            "http://LOCALHOST../",
            "http://api.localhost./v1",
            "http://printer.local./status",
            "http://./",
        ] {
            assert!(
                parse_safe_http_url(blocked).is_err(),
                "expected block for {blocked}"
            );
        }
    }

    #[test]
    fn normalize_host_borrows_when_lowercase_and_allocates_only_for_uppercase() {
        assert!(matches!(
            normalize_host("example.com"),
            Cow::Borrowed("example.com")
        ));
        assert!(matches!(
            normalize_host("example.com.."),
            Cow::Borrowed("example.com")
        ));
        let owned = normalize_host("Example.COM.");
        assert!(matches!(owned, Cow::Owned(_)));
        assert_eq!(owned.as_ref(), "example.com");
    }
}
