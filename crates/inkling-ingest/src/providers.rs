//! Declarative provider registry for classifying URLs and allowlisting safe embeds.

use inkling_protocol::ItemKind;
use url::Url;

#[inline]
#[must_use]
fn is_allowed_embed_host(host: &str) -> bool {
    let exact = match host.len() {
        8 => host.eq_ignore_ascii_case("loom.com"),
        10 => host.eq_ignore_ascii_case("codepen.io"),
        11 => host.eq_ignore_ascii_case("youtube.com"),
        12 => {
            host.eq_ignore_ascii_case("www.loom.com")
                || host.eq_ignore_ascii_case("substack.com")
                || host.eq_ignore_ascii_case("bandcamp.com")
        }
        13 => host.eq_ignore_ascii_case("www.figma.com"),
        14 => host.eq_ignore_ascii_case("embed.bsky.app"),
        15 => {
            host.eq_ignore_ascii_case("www.youtube.com")
                || host.eq_ignore_ascii_case("gist.github.com")
        }
        16 => {
            host.eq_ignore_ascii_case("player.vimeo.com")
                || host.eq_ignore_ascii_case("open.spotify.com")
                || host.eq_ignore_ascii_case("w.soundcloud.com")
        }
        20 => host.eq_ignore_ascii_case("youtube-nocookie.com"),
        24 => host.eq_ignore_ascii_case("www.youtube-nocookie.com"),
        _ => false,
    };
    exact || ends_with_ascii_ci(host, ".substack.com")
}

/// Returns true only when `raw_url` is an HTTPS URL targeting an allowlisted embed host.
#[must_use]
pub fn is_allowed_embed_url(raw_url: &str) -> bool {
    let trimmed = raw_url.trim();
    if !starts_with_ascii_ci(trimmed, "https://") {
        return false;
    }
    let after_scheme = &trimmed[8..];
    let bytes = after_scheme.as_bytes();
    let mut auth_end = bytes.len();
    let mut needs_full_parse = false;
    for (idx, &b) in bytes.iter().enumerate() {
        match b {
            b'/' | b'?' | b'#' => {
                auth_end = idx;
                break;
            }
            b'@' | b':' | b'\\' | b'%' | 0..=0x20 | 0x7F..=0xFF => {
                needs_full_parse = true;
                break;
            }
            _ => {}
        }
    }
    if !needs_full_parse {
        let host = &after_scheme[..auth_end];
        if host.is_empty() || !is_allowed_embed_host(host) {
            return false;
        }
        // Check that host has only valid ASCII domain label chars (no double dots/leading hyphen)
        // and no control bytes in the remainder; otherwise fall back to `Url::parse`.
        let clean_host = host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
            && !host.starts_with('.')
            && !host.ends_with('.');
        let clean_rest = bytes[auth_end..]
            .iter()
            .all(|&b| (0x21..=0x7E).contains(&b));
        if clean_host && clean_rest {
            return true;
        }
    }
    let Ok(parsed) = Url::parse(trimmed) else {
        return false;
    };
    if parsed.scheme() != "https" {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    is_allowed_embed_host(host)
}

#[inline]
#[must_use]
fn classify_extension(ext: &str) -> Option<ItemKind> {
    let bytes = ext.as_bytes();
    let first = bytes.first().copied()?.to_ascii_lowercase();
    match (bytes.len(), first) {
        (2, b'g') if ext.eq_ignore_ascii_case("gz") => Some(ItemKind::File),
        (3, b'p') => {
            if ext.eq_ignore_ascii_case("pdf") {
                Some(ItemKind::Pdf)
            } else if ext.eq_ignore_ascii_case("png") {
                Some(ItemKind::Image)
            } else {
                None
            }
        }
        (3, b'j') if ext.eq_ignore_ascii_case("jpg") => Some(ItemKind::Image),
        (3, b'g') if ext.eq_ignore_ascii_case("gif") => Some(ItemKind::Image),
        (3, b's') if ext.eq_ignore_ascii_case("svg") => Some(ItemKind::Image),
        (3, b'b') if ext.eq_ignore_ascii_case("bmp") => Some(ItemKind::Image),
        (3, b'z') if ext.eq_ignore_ascii_case("zip") => Some(ItemKind::File),
        (3, b't') if ext.eq_ignore_ascii_case("tar") => Some(ItemKind::File),
        (3, b'd') if ext.eq_ignore_ascii_case("dmg") || ext.eq_ignore_ascii_case("deb") => {
            Some(ItemKind::File)
        }
        (3, b'e') if ext.eq_ignore_ascii_case("exe") => Some(ItemKind::File),
        (4, b'j') if ext.eq_ignore_ascii_case("jpeg") => Some(ItemKind::Image),
        (4, b'w') if ext.eq_ignore_ascii_case("webp") => Some(ItemKind::Image),
        (4, b'a') if ext.eq_ignore_ascii_case("avif") => Some(ItemKind::Image),
        (4, b'e') if ext.eq_ignore_ascii_case("epub") => Some(ItemKind::File),
        (8, b'a') if ext.eq_ignore_ascii_case("appimage") => Some(ItemKind::File),
        _ => None,
    }
}

/// Classifies a URL into an `ItemKind` across social posts, video platforms,
/// book catalogs, direct images, PDFs, files, and general articles.
#[must_use]
pub fn classify_url(url: &Url) -> ItemKind {
    let raw_host = url.host_str().unwrap_or("");
    let host = strip_www_prefix(raw_host);
    let path = url.path();
    let ext = path
        .rsplit('/')
        .next()
        .and_then(|seg| seg.rsplit_once('.'))
        .map(|(_, e)| e);

    if let Some(kind) = ext.and_then(classify_extension) {
        return kind;
    }

    // Dispatch known provider hosts by final ASCII byte so unrelated TLDs skip all host scans.
    if let Some(&last_byte) = host.as_bytes().last() {
        match last_byte.to_ascii_lowercase() {
            b'g' => {
                if is_arxiv_pdf(host, path) {
                    return ItemKind::Pdf;
                }
                if (host.eq_ignore_ascii_case("openlibrary.org")
                    && (starts_with_ascii_ci(path, "/books/")
                        || starts_with_ascii_ci(path, "/works/")))
                    || (host.eq_ignore_ascii_case("bookshop.org")
                        && starts_with_ascii_ci(path, "/p/books/"))
                {
                    return ItemKind::Book;
                }
            }
            b'm' => {
                if host.eq_ignore_ascii_case("pbs.twimg.com")
                    || host.eq_ignore_ascii_case("i.imgur.com")
                {
                    return ItemKind::Image;
                }
                if (host.eq_ignore_ascii_case("goodreads.com")
                    && starts_with_ascii_ci(path, "/book/"))
                    || (host.eq_ignore_ascii_case("app.thestorygraph.com")
                        && starts_with_ascii_ci(path, "/books/"))
                    || host.eq_ignore_ascii_case("books.google.com")
                {
                    return ItemKind::Book;
                }
                if is_com_video_host(host) {
                    return ItemKind::Video;
                }
                if is_com_post_url(host, path) {
                    return ItemKind::Post;
                }
            }
            b't' => {
                if host.eq_ignore_ascii_case("i.redd.it") {
                    return ItemKind::Image;
                }
                if host.eq_ignore_ascii_case("threads.net") && contains_ascii_ci(path, "/post/") {
                    return ItemKind::Post;
                }
            }
            b'e' if matches_host_or_subdomain(host, "youtu.be") => {
                return ItemKind::Video;
            }
            b'v' if matches_host_or_subdomain(host, "twitch.tv")
                || matches_host_or_subdomain(host, "nebula.tv") =>
            {
                return ItemKind::Video;
            }
            b'p' if matches_host_or_subdomain(host, "bsky.app")
                && contains_ascii_ci(path, "/post/") =>
            {
                return ItemKind::Post;
            }
            b's' if host.eq_ignore_ascii_case("lobste.rs") && starts_with_ascii_ci(path, "/s/") => {
                return ItemKind::Post;
            }
            _ => {}
        }
    }

    if is_fediverse_post(path) {
        return ItemKind::Post;
    }
    if crate::book::isbn_in_link(url).is_some() {
        return ItemKind::Book;
    }
    ItemKind::Article
}

#[inline]
#[must_use]
fn is_com_video_host(host: &str) -> bool {
    matches_host_or_subdomain(host, "youtube.com")
        || matches_host_or_subdomain(host, "youtube-nocookie.com")
        || matches_host_or_subdomain(host, "vimeo.com")
        || matches_host_or_subdomain(host, "loom.com")
        || matches_host_or_subdomain(host, "tiktok.com")
        || matches_host_or_subdomain(host, "dailymotion.com")
        || matches_host_or_subdomain(host, "streamable.com")
        || matches_host_or_subdomain(host, "wistia.com")
}

#[inline]
#[must_use]
fn is_com_post_url(host: &str, path: &str) -> bool {
    ((host.eq_ignore_ascii_case("x.com") || host.eq_ignore_ascii_case("twitter.com"))
        && contains_ascii_ci(path, "/status/"))
        || (host.eq_ignore_ascii_case("threads.com") && contains_ascii_ci(path, "/post/"))
        || (matches_host_or_subdomain(host, "reddit.com") && contains_ascii_ci(path, "/comments/"))
        || (host.eq_ignore_ascii_case("news.ycombinator.com") && path.eq_ignore_ascii_case("/item"))
        || (host.eq_ignore_ascii_case("linkedin.com")
            && (starts_with_ascii_ci(path, "/posts/")
                || starts_with_ascii_ci(path, "/feed/update/")))
        || is_substack_note(host, path)
        || is_github_gist(host, path)
}

#[must_use]
fn strip_www_prefix(host: &str) -> &str {
    if starts_with_ascii_ci(host, "www.") {
        &host[4..]
    } else {
        host
    }
}

#[must_use]
fn starts_with_ascii_ci(haystack: &str, prefix: &str) -> bool {
    haystack
        .as_bytes()
        .get(..prefix.len())
        .is_some_and(|slice| slice.eq_ignore_ascii_case(prefix.as_bytes()))
}

#[must_use]
fn ends_with_ascii_ci(haystack: &str, suffix: &str) -> bool {
    let Some(start) = haystack.len().checked_sub(suffix.len()) else {
        return false;
    };
    haystack.as_bytes()[start..].eq_ignore_ascii_case(suffix.as_bytes())
}

#[must_use]
fn contains_ascii_ci(haystack: &str, needle: &str) -> bool {
    let needle_bytes = needle.as_bytes();
    if needle_bytes.is_empty() {
        return true;
    }
    haystack
        .as_bytes()
        .windows(needle_bytes.len())
        .any(|window| window.eq_ignore_ascii_case(needle_bytes))
}

#[must_use]
fn matches_host_or_subdomain(host: &str, domain: &str) -> bool {
    if host.eq_ignore_ascii_case(domain) {
        return true;
    }
    let Some(dot_idx) = host.len().checked_sub(domain.len() + 1) else {
        return false;
    };
    let bytes = host.as_bytes();
    bytes[dot_idx] == b'.' && bytes[dot_idx + 1..].eq_ignore_ascii_case(domain.as_bytes())
}

#[must_use]
fn is_arxiv_pdf(host: &str, path: &str) -> bool {
    matches_host_or_subdomain(host, "arxiv.org") && starts_with_ascii_ci(path, "/pdf/")
}

#[must_use]
fn is_substack_note(host: &str, path: &str) -> bool {
    matches_host_or_subdomain(host, "substack.com")
        && (contains_ascii_ci(path, "/note/") || starts_with_ascii_ci(path, "/home/post/"))
}

#[must_use]
fn is_github_gist(host: &str, path: &str) -> bool {
    if !host.eq_ignore_ascii_case("gist.github.com") {
        return false;
    }
    let mut segments = path.split('/').filter(|s| !s.is_empty());
    let _owner = segments.next();
    segments
        .next()
        .is_some_and(|gist_id| gist_id.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[must_use]
fn is_fediverse_post(path: &str) -> bool {
    let trimmed = path.trim_start_matches('/');
    let Some(&first_byte) = trimmed.as_bytes().first() else {
        return false;
    };
    if !matches!(first_byte, b'@' | b'u' | b'U') {
        return false;
    }
    let mut segments = trimmed.split('/').filter(|s| !s.is_empty());
    let first = segments.next();
    let second = segments.next();
    let third = segments.next();
    let fourth = segments.next();

    match (first, second, third, fourth) {
        // Mastodon / Pleroma: /@user/1122334455
        (Some(user), Some(id), _, _)
            if user.starts_with('@') && id.bytes().all(|b| b.is_ascii_digit()) =>
        {
            true
        }
        // ActivityPub canonical Mastodon status: /users/<user>/statuses/<id>
        (Some(seg0), Some(_), Some(seg2), Some(id))
            if seg0.eq_ignore_ascii_case("users")
                && seg2.eq_ignore_ascii_case("statuses")
                && id.bytes().all(|b| b.is_ascii_digit()) =>
        {
            true
        }
        // GoToSocial / Mastodon alternate: /@user/statuses/<id> or /@user/posts/<id>
        (Some(user), Some(seg1), Some(_id), _)
            if user.starts_with('@')
                && (seg1.eq_ignore_ascii_case("statuses")
                    || seg1.eq_ignore_ascii_case("posts")) =>
        {
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_broad_provider_matrix() {
        let cases = [
            ("https://x.com/rustlang/status/12345", ItemKind::Post),
            (
                "https://bsky.app/profile/alice.bsky.social/post/3kabc",
                ItemKind::Post,
            ),
            (
                "https://staging.bsky.app/profile/alice.bsky.social/post/3kabc",
                ItemKind::Post,
            ),
            ("https://mastodon.social/@rust/1122334455", ItemKind::Post),
            (
                "https://hachyderm.io/users/rust/statuses/1122334455",
                ItemKind::Post,
            ),
            ("https://fosstodon.org/@alice/posts/01HQXYZ", ItemKind::Post),
            ("https://substack.com/@author/note/c-12345", ItemKind::Post),
            ("https://substack.com/home/post/p-98765", ItemKind::Post),
            (
                "https://newsletter.substack.com/p/systems-design",
                ItemKind::Article,
            ),
            (
                "https://gist.github.com/octocat/6cad326836d38bd3a7ae",
                ItemKind::Post,
            ),
            ("https://www.threads.net/@user/post/C123", ItemKind::Post),
            (
                "https://old.reddit.com/r/rust/comments/abc123/title/",
                ItemKind::Post,
            ),
            ("https://news.ycombinator.com/item?id=42000", ItemKind::Post),
            ("https://lobste.rs/s/xyz123/rust", ItemKind::Post),
            (
                "https://www.linkedin.com/posts/alice_rust-activity-123",
                ItemKind::Post,
            ),
            ("https://youtu.be/dQw4w9WgXcQ", ItemKind::Video),
            ("https://www.twitch.tv/videos/12345", ItemKind::Video),
            ("https://www.loom.com/share/abcdef", ItemKind::Video),
            ("https://nebula.tv/videos/clean-code", ItemKind::Video),
            ("https://openlibrary.org/works/OL12345W", ItemKind::Book),
            ("https://www.goodreads.com/book/show/12345", ItemKind::Book),
            (
                "https://bookshop.org/p/books/rust-programming/123",
                ItemKind::Book,
            ),
            ("https://arxiv.org/pdf/2501.00001", ItemKind::Pdf),
            ("https://export.arxiv.org/pdf/2501.00001", ItemKind::Pdf),
            ("https://arxiv.org/abs/2501.00001", ItemKind::Article),
            ("https://i.redd.it/sample.png", ItemKind::Image),
            ("https://example.com/archive.epub", ItemKind::File),
            ("https://example.com/blog/post", ItemKind::Article),
        ];
        for (raw, expected) in cases {
            let url = Url::parse(raw).expect("valid url");
            assert_eq!(classify_url(&url), expected, "url={raw}");
        }
    }

    #[test]
    fn matches_mixed_case_hosts_paths_and_subdomains_without_allocating() {
        let cases = [
            ("https://ARXIV.ORG/PDF/2501.00001", ItemKind::Pdf),
            ("https://example.com/REPORT.PDF", ItemKind::Pdf),
            ("https://example.com/PHOTO.WEBP", ItemKind::Image),
            ("https://example.com/BOOK.EPUB", ItemKind::File),
            (
                "https://OLD.REDDIT.COM/r/rust/COMMENTS/abc/title",
                ItemKind::Post,
            ),
            ("https://M.YOUTUBE.COM/watch?v=123", ItemKind::Video),
            ("https://notyoutube.com/watch?v=123", ItemKind::Article),
            (
                "https://hachyderm.io/USERS/rust/STATUSES/999",
                ItemKind::Post,
            ),
        ];
        for (raw, expected) in cases {
            let url = Url::parse(raw).expect("valid url");
            assert_eq!(classify_url(&url), expected, "url={raw}");
        }
        assert!(is_allowed_embed_url("https://WWW.YOUTUBE.COM/embed/abc"));
        assert!(is_allowed_embed_url("https://BLOG.SUBSTACK.COM/embed"));
        assert!(!is_allowed_embed_url("https://evilsubstack.com/embed"));
    }

    #[test]
    fn allowlists_safe_https_embeds_only() {
        assert!(is_allowed_embed_url(
            "https://www.youtube-nocookie.com/embed/abc"
        ));
        assert!(is_allowed_embed_url("https://www.loom.com/embed/123"));
        assert!(is_allowed_embed_url("https://embed.bsky.app/post/1"));
        assert!(is_allowed_embed_url(
            "https://gist.github.com/octocat/6cad326836d38bd3a7ae"
        ));
        assert!(is_allowed_embed_url(
            "https://newsletter.substack.com/embed"
        ));
        assert!(!is_allowed_embed_url("http://www.youtube.com/embed/abc"));
        assert!(!is_allowed_embed_url("https://evil.example/embed"));
    }
}
