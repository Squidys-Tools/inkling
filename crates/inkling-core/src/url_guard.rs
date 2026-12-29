use std::borrow::Cow;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use thiserror::Error;
use url::{Host, Url};

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UrlError {
    #[error("invalid URL: {0}")]
    Invalid(String),
    #[error("unsupported URL scheme `{0}`; only http and https are allowed")]
    UnsupportedScheme(String),
    #[error("URL host `{0}` is not reachable from the public internet")]
    BlockedHost(String),
    #[error("URL must not contain embedded userinfo credentials")]
    EmbeddedCredentials,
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

#[must_use]
fn authority_contains_userinfo(raw: &str) -> bool {
    let Some((_, rest)) = raw.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    authority.contains('@')
}

/// Returns true if a normalized lowercase hostname targets loopback, local-network
/// reserved suffixes (`.localhost`, `.local`, `.internal`, `.localdomain`, `.home.arpa`),
/// or known cloud instance metadata endpoints.
#[must_use]
pub fn is_blocked_hostname(normalized_host: &str) -> bool {
    // Every blocked exact host and suffix ends in one of {t, n, a, g, l}, so common
    // public TLDs (.com, .org, .net, .dev, .io, .rs, etc.) reject in O(1) without scanning.
    let bytes = normalized_host.as_bytes();
    match bytes.last() {
        Some(b't') => bytes == b"localhost" || bytes.ends_with(b".localhost"),
        Some(b'n') => bytes == b"localhost.localdomain" || bytes.ends_with(b".localdomain"),
        Some(b'a') => {
            bytes == b"metadata" || bytes == b"instance-data" || bytes.ends_with(b".home.arpa")
        }
        Some(b'g') => bytes == b"metadata.goog",
        Some(b'l') => bytes.ends_with(b".local") || bytes.ends_with(b".internal"),
        _ => false,
    }
}

pub fn parse_safe_http_url(raw: &str) -> Result<Url, UrlError> {
    let trimmed = raw.trim();
    let mut parsed = Url::parse(trimmed).map_err(|err| UrlError::Invalid(err.to_string()))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => return Err(UrlError::UnsupportedScheme(other.to_owned())),
    }
    if !parsed.username().is_empty()
        || parsed.password().is_some()
        || authority_contains_userinfo(trimmed)
    {
        return Err(UrlError::EmbeddedCredentials);
    }
    match parsed.host() {
        None => return Err(UrlError::Invalid("missing host".to_owned())),
        Some(Host::Ipv4(v4)) => {
            if !is_safe_ipv4(v4) {
                return Err(UrlError::BlockedHost(v4.to_string()));
            }
        }
        Some(Host::Ipv6(v6)) => {
            if !is_safe_ipv6(v6) {
                return Err(UrlError::BlockedHost(format!("[{v6}]")));
            }
        }
        Some(Host::Domain(raw_host)) => {
            if !raw_host.ends_with('.') {
                // `url::Url` already lowercases ASCII domain labels on parse.
                if raw_host.is_empty() {
                    return Err(UrlError::Invalid("empty host".to_owned()));
                }
                if is_blocked_hostname(raw_host) {
                    return Err(UrlError::BlockedHost(raw_host.to_owned()));
                }
                return Ok(parsed);
            }
            let normalized = normalize_host(raw_host);
            if normalized.is_empty() {
                return Err(UrlError::Invalid("empty host".to_owned()));
            }
            if is_blocked_hostname(&normalized) {
                return Err(UrlError::BlockedHost(raw_host.to_owned()));
            }
            if normalized
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_digit)
                && let Ok(ip) = normalized.parse::<IpAddr>()
                && !is_safe_fetch_ip(ip)
            {
                return Err(UrlError::BlockedHost(raw_host.to_owned()));
            }
            let updated = normalized.into_owned();
            parsed
                .set_host(Some(&updated))
                .map_err(|err| UrlError::Invalid(err.to_string()))?;
        }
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

const fn is_safe_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    let is_this_network = octets[0] == 0;
    let is_cgnat = octets[0] == 100 && (octets[1] & 0b1100_0000) == 64;
    let is_ietf_protocol = octets[0] == 192 && octets[1] == 0 && octets[2] == 0;
    let is_6to4_relay = octets[0] == 192 && octets[1] == 88 && octets[2] == 99;
    let is_benchmark = octets[0] == 198 && (octets[1] == 18 || octets[1] == 19);
    let is_reserved = octets[0] >= 240;
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        || is_this_network
        || is_cgnat
        || is_ietf_protocol
        || is_6to4_relay
        || is_benchmark
        || is_reserved)
}

/// Extracts an embedded IPv4 address from IPv4-mapped (`::ffff:0:0/96`),
/// IPv4-translated (`::ffff:0:0:0/96`), NAT64 (`64:ff9b::/96`), 6to4 (`2002::/16`),
/// or deprecated IPv4-compatible (`::/96`) IPv6 encodings.
#[must_use]
pub fn extract_embedded_ipv4(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return Some(mapped);
    }
    let segs = ip.segments();
    // IPv4-translated (RFC 2765): ::ffff:0:a.b.c.d
    if segs[0] == 0
        && segs[1] == 0
        && segs[2] == 0
        && segs[3] == 0
        && segs[4] == 0xffff
        && segs[5] == 0
    {
        return Some(ipv4_from_segments(segs[6], segs[7]));
    }
    // NAT64 well-known prefix (RFC 6052): 64:ff9b::/96
    if segs[0] == 0x0064
        && segs[1] == 0xff9b
        && segs[2] == 0
        && segs[3] == 0
        && segs[4] == 0
        && segs[5] == 0
    {
        return Some(ipv4_from_segments(segs[6], segs[7]));
    }
    // 6to4 (RFC 3056): 2002:aabb:ccdd::/16
    if segs[0] == 0x2002 {
        return Some(ipv4_from_segments(segs[1], segs[2]));
    }
    // Deprecated IPv4-compatible (::/96 excluding :: and ::1)
    if segs[0] == 0
        && segs[1] == 0
        && segs[2] == 0
        && segs[3] == 0
        && segs[4] == 0
        && segs[5] == 0
        && !ip.is_unspecified()
        && !ip.is_loopback()
    {
        return Some(ipv4_from_segments(segs[6], segs[7]));
    }
    None
}

#[must_use]
const fn ipv4_from_segments(hi: u16, lo: u16) -> Ipv4Addr {
    let [a, b] = hi.to_be_bytes();
    let [c, d] = lo.to_be_bytes();
    Ipv4Addr::new(a, b, c, d)
}

fn is_safe_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(embedded) = extract_embedded_ipv4(ip) {
        return is_safe_ipv4(embedded);
    }
    let [first, second, third, fourth, ..] = ip.segments();
    let is_unique_local = (first & 0xfe00) == 0xfc00;
    let is_link_local = (first & 0xffc0) == 0xfe80;
    let is_site_local = (first & 0xffc0) == 0xfec0;
    let is_documentation = first == 0x2001 && second == 0x0db8;
    let is_benchmark = first == 0x2001 && second == 0x0002 && third == 0;
    let is_discard = first == 0x0100 && second == 0 && third == 0 && fourth == 0;
    let is_teredo = first == 0x2001 && second == 0x0000;
    let is_orchid = first == 0x2001 && (second & 0xfff0) == 0x0020;
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || is_unique_local
        || is_link_local
        || is_site_local
        || is_documentation
        || is_benchmark
        || is_discard
        || is_teredo
        || is_orchid)
}

enum FastLabel {
    Found(String),
    Empty,
    Fallback,
}

/// Fast-path host extractor for clean ASCII `http://` and `https://` URLs,
/// avoiding full `url::Url` parsing and allocation on the common path.
fn fast_display_source_label(raw: &str) -> FastLabel {
    let trimmed = raw.trim_ascii();
    let bytes = trimmed.as_bytes();
    let rest_start = if bytes.len() >= 8 && bytes[..8].eq_ignore_ascii_case(b"https://") {
        8
    } else if bytes.len() >= 7 && bytes[..7].eq_ignore_ascii_case(b"http://") {
        7
    } else {
        return FastLabel::Fallback;
    };
    let rest = &trimmed[rest_start..];
    let rest_bytes = rest.as_bytes();
    let mut auth_end = rest_bytes.len();
    let mut colon_idx: Option<usize> = None;
    for (idx, &b) in rest_bytes.iter().enumerate() {
        match b {
            b'/' | b'?' | b'#' => {
                auth_end = idx;
                break;
            }
            b':' => {
                if colon_idx.is_some() {
                    return FastLabel::Fallback;
                }
                colon_idx = Some(idx);
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' => {}
            _ => return FastLabel::Fallback,
        }
    }
    if let Some(ci) = colon_idx {
        let port_str = &rest[ci + 1..auth_end];
        if !port_str.is_empty() && port_str.parse::<u16>().is_err() {
            return FastLabel::Fallback;
        }
    }
    // Verify remainder has no ASCII control chars or backslashes that could invalidate WHATWG parse.
    if rest_bytes[auth_end..]
        .iter()
        .any(|&b| b < 0x20 || b == 0x7F)
    {
        return FastLabel::Fallback;
    }
    let host_raw = &rest[..colon_idx.unwrap_or(auth_end)];
    if host_raw.is_empty()
        || host_raw.starts_with('.')
        || host_raw.contains("..")
        || host_raw.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    {
        // Defer edge cases (empty, IPv4/numeric normalization, consecutive dots) to `Url::parse`.
        return FastLabel::Fallback;
    }
    let trimmed_host = host_raw.trim_end_matches('.');
    if trimmed_host.is_empty() {
        return FastLabel::Empty;
    }
    let stripped =
        if trimmed_host.len() >= 4 && trimmed_host.as_bytes()[..4].eq_ignore_ascii_case(b"www.") {
            &trimmed_host[4..]
        } else {
            trimmed_host
        };
    if stripped.bytes().any(|b| b.is_ascii_uppercase()) {
        FastLabel::Found(stripped.to_ascii_lowercase())
    } else {
        FastLabel::Found(stripped.to_owned())
    }
}

/// Extracts a clean display label (e.g. `example.com`) from a URL string.
pub fn display_source_label(raw: &str) -> Option<String> {
    match fast_display_source_label(raw) {
        FastLabel::Found(label) => return Some(label),
        FastLabel::Empty => return None,
        FastLabel::Fallback => {}
    }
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

    #[test]
    fn blocks_ipv4_mapped_and_embedded_ipv6_ssrf_targets() {
        for blocked in [
            "http://[::ffff:127.0.0.1]/admin",
            "http://[::ffff:7f00:1]/admin",
            "http://[::ffff:169.254.169.254]/latest/meta-data/",
            "http://[::ffff:a9fe:a9fe]/latest/meta-data/",
            "http://[::ffff:10.0.0.1]/",
            "http://[::ffff:192.168.1.1]/",
            "http://[::ffff:100.64.0.1]/",
            "http://[::ffff:0:127.0.0.1]/",
            "http://[64:ff9b::127.0.0.1]/",
            "http://[64:ff9b::169.254.169.254]/",
            "http://[2002:7f00:0001::1]/",
            "http://[2002:a9fe:a9fe::1]/",
            "http://[::127.0.0.1]/",
            "http://[::169.254.169.254]/",
        ] {
            assert!(
                matches!(parse_safe_http_url(blocked), Err(UrlError::BlockedHost(_))),
                "expected BlockedHost for {blocked}"
            );
        }

        // Public IPv4-mapped IPv6 address remains permitted.
        let public_mapped: IpAddr = "::ffff:93.184.216.34".parse().expect("ip");
        assert!(is_safe_fetch_ip(public_mapped));
    }

    #[test]
    fn blocks_cgnat_multicast_benchmark_and_documentation_ranges() {
        for blocked in [
            "0.0.0.1",
            "100.64.0.0",
            "100.64.0.1",
            "100.127.255.254",
            "192.0.0.1",
            "192.0.2.1",
            "192.88.99.1",
            "198.18.0.1",
            "198.19.255.254",
            "198.51.100.42",
            "203.0.113.7",
            "224.0.0.1",
            "239.255.255.250",
            "240.0.0.1",
            "255.255.255.255",
            "2001:db8::1",
            "2001:2::1",
            "100::1",
            "2001::1",
            "2001:20::1",
            "fec0::1",
            "ff02::1",
        ] {
            let ip: IpAddr = blocked.parse().expect("valid ip");
            assert!(!is_safe_fetch_ip(ip), "expected blocked IP {blocked}");
        }

        // Adjacent globally routable boundaries remain allowed.
        for allowed in [
            "100.63.255.254",
            "100.128.0.1",
            "198.17.255.254",
            "198.20.0.1",
            "93.184.216.34",
            "2606:2800:220:1:248:1893:25c8:1946",
        ] {
            let ip: IpAddr = allowed.parse().expect("valid ip");
            assert!(is_safe_fetch_ip(ip), "expected allowed IP {allowed}");
        }
    }

    #[test]
    fn rejects_embedded_userinfo_credentials_but_allows_at_in_path_or_query() {
        for bad in [
            "https://user:pass@example.com/article",
            "https://alice@example.com/private",
            "https://:secret@example.com/",
            "http://@example.com/",
            "https://example.com@127.0.0.1/",
        ] {
            assert_eq!(
                parse_safe_http_url(bad),
                Err(UrlError::EmbeddedCredentials),
                "expected EmbeddedCredentials for {bad}"
            );
        }

        let valid_path = parse_safe_http_url("https://example.com/@author/post?contact=a@b.com")
            .expect("path/query @ must remain valid");
        assert_eq!(valid_path.host_str(), Some("example.com"));
    }

    #[test]
    fn rejects_cloud_metadata_and_internal_local_suffix_hostnames() {
        for blocked in [
            "http://metadata.google.internal/computeMetadata/v1/",
            "http://METADATA.GOOGLE.INTERNAL./computeMetadata/v1/",
            "http://metadata.goog/computeMetadata/v1/",
            "http://metadata/latest/meta-data/",
            "http://instance-data/latest/meta-data/",
            "http://instance-data.ec2.internal/",
            "http://service.internal/secret",
            "http://db.prod.internal./status",
            "http://printer.local/admin",
            "http://sub.localhost/api",
            "http://box.localdomain/",
            "http://router.home.arpa/",
        ] {
            assert!(
                matches!(parse_safe_http_url(blocked), Err(UrlError::BlockedHost(_))),
                "expected BlockedHost for {blocked}"
            );
        }

        // Public domains containing these substrings as non-suffix labels remain allowed.
        for allowed in [
            "https://internal.example.com/docs",
            "https://local.example.org/page",
            "https://metadata.example.net/schema",
        ] {
            assert!(
                parse_safe_http_url(allowed).is_ok(),
                "expected allowed URL {allowed}"
            );
        }
    }
}
