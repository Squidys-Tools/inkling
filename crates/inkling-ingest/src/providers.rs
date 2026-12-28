//! Declarative provider registry for classifying URLs and allowlisting safe embeds.

use inkling_protocol::ItemKind;
use url::Url;

const ALLOWED_EMBED_HOSTS: &[&str] = &[
    "youtube.com",
    "www.youtube.com",
    "youtube-nocookie.com",
    "www.youtube-nocookie.com",
    "player.vimeo.com",
    "open.spotify.com",
    "bandcamp.com",
    "www.loom.com",
    "loom.com",
    "w.soundcloud.com",
    "codepen.io",
    "www.figma.com",
    "embed.bsky.app",
    "gist.github.com",
    "substack.com",
];

const VIDEO_HOSTS: &[&str] = &[
    "youtube.com",
    "youtu.be",
    "youtube-nocookie.com",
    "vimeo.com",
    "player.vimeo.com",
    "twitch.tv",
    "clips.twitch.tv",
    "loom.com",
    "tiktok.com",
    "dailymotion.com",
    "nebula.tv",
    "streamable.com",
    "wistia.com",
];

const IMAGE_HOSTS: &[&str] = &["pbs.twimg.com", "i.redd.it", "i.imgur.com"];

const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "avif", "svg", "bmp"];
const FILE_EXTENSIONS: &[&str] = &["epub", "zip", "tar", "gz", "dmg", "exe", "deb", "appimage"];

/// Returns true only when `raw_url` is an HTTPS URL targeting an allowlisted embed host.
pub fn is_allowed_embed_url(raw_url: &str) -> bool {
    let Ok(parsed) = Url::parse(raw_url.trim()) else {
        return false;
    };
    if parsed.scheme() != "https" {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    ALLOWED_EMBED_HOSTS.contains(&lower.as_str()) || lower.ends_with(".substack.com")
}

/// Classifies a URL into an `ItemKind` across social posts, video platforms,
/// book catalogs, direct images, PDFs, files, and general articles.
pub fn classify_url(url: &Url) -> ItemKind {
    let raw_host = url.host_str().map_or_default(str::to_ascii_lowercase);
    let host = raw_host.strip_prefix("www.").unwrap_or(&raw_host);
    let path = url.path().to_ascii_lowercase();
    let ext = path
        .rsplit('/')
        .next()
        .and_then(|seg| seg.rsplit_once('.'))
        .map(|(_, e)| e);

    if ext == Some("pdf") || is_arxiv_pdf(host, &path) {
        return ItemKind::Pdf;
    }
    if ext.is_some_and(|e| IMAGE_EXTENSIONS.contains(&e)) || IMAGE_HOSTS.contains(&host) {
        return ItemKind::Image;
    }
    if ext.is_some_and(|e| FILE_EXTENSIONS.contains(&e)) {
        return ItemKind::File;
    }
    if is_book_url(host, &path) {
        return ItemKind::Book;
    }
    if is_video_url(host) {
        return ItemKind::Video;
    }
    if is_post_url(host, &path) {
        return ItemKind::Post;
    }
    ItemKind::Article
}

fn is_arxiv_pdf(host: &str, path: &str) -> bool {
    (host == "arxiv.org" || host.ends_with(".arxiv.org")) && path.starts_with("/pdf/")
}

fn is_video_url(host: &str) -> bool {
    VIDEO_HOSTS
        .iter()
        .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
}

fn is_book_url(host: &str, path: &str) -> bool {
    (host == "openlibrary.org" && (path.starts_with("/books/") || path.starts_with("/works/")))
        || (host == "goodreads.com" && path.starts_with("/book/"))
        || (host == "bookshop.org" && path.starts_with("/p/books/"))
        || (host == "app.thestorygraph.com" && path.starts_with("/books/"))
        || host == "books.google.com"
}

fn is_post_url(host: &str, path: &str) -> bool {
    (matches!(host, "x.com" | "twitter.com") && path.contains("/status/"))
        || ((host == "bsky.app" || host.ends_with(".bsky.app")) && path.contains("/post/"))
        || (matches!(host, "threads.net" | "threads.com") && path.contains("/post/"))
        || ((host == "reddit.com" || host.ends_with(".reddit.com")) && path.contains("/comments/"))
        || (host == "news.ycombinator.com" && path == "/item")
        || (host == "lobste.rs" && path.starts_with("/s/"))
        || (host == "linkedin.com"
            && (path.starts_with("/posts/") || path.starts_with("/feed/update/")))
        || is_substack_note(host, path)
        || is_github_gist(host, path)
        || is_fediverse_post(path)
}

fn is_substack_note(host: &str, path: &str) -> bool {
    (host == "substack.com" || host.ends_with(".substack.com"))
        && (path.contains("/note/") || path.starts_with("/home/post/"))
}

fn is_github_gist(host: &str, path: &str) -> bool {
    if host != "gist.github.com" {
        return false;
    }
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    segments.len() >= 2 && segments[1].bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_fediverse_post(path: &str) -> bool {
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    match segments.as_slice() {
        // Mastodon / Pleroma: /@user/1122334455
        [user, id, ..]
            if user.starts_with('@')
                && !id.is_empty()
                && id.chars().all(|c| c.is_ascii_digit()) =>
        {
            true
        }
        // ActivityPub canonical Mastodon status: /users/<user>/statuses/<id>
        ["users", _, "statuses", id, ..]
            if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) =>
        {
            true
        }
        // GoToSocial / Mastodon alternate: /@user/statuses/<id> or /@user/posts/<id>
        [user, "statuses" | "posts", id, ..] if user.starts_with('@') && !id.is_empty() => true,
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
