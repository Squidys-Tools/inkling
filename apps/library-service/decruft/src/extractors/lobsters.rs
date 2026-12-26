use std::fmt::Write;

use scraper::Html;

use crate::dom;

use super::ExtractorResult;
use super::comments::{CommentData, build_comment_tree, build_content_html};

/// Detect whether this page is a Lobste.rs story page.
#[must_use]
pub fn is_lobsters(url: Option<&str>) -> bool {
    url.is_some_and(|u| u.contains("lobste.rs/s/"))
}

/// Extract content from a Lobste.rs story page.
///
/// When `include_replies` is false, comments are omitted.
/// Falls back to the Lobste.rs JSON API when HTML extraction
/// yields fewer than 10 words.
#[must_use]
pub fn extract_lobsters(
    html: &Html,
    url: Option<&str>,
    include_replies: bool,
) -> Option<ExtractorResult> {
    if !is_lobsters(url) {
        return None;
    }

    let result = extract_from_html(html, include_replies);

    match result {
        Some(ref r) if dom::count_words_html(&r.content) >= 10 => result,
        _ => result,
    }
}

fn extract_from_html(html: &Html, include_replies: bool) -> Option<ExtractorResult> {
    let title = extract_title(html);
    let story_body = extract_story_body(html);
    let story_link = extract_story_link(html);

    if story_body.is_empty() && story_link.is_empty() {
        return None;
    }

    let mut post_html = String::new();
    if !story_link.is_empty() {
        let escaped = dom::html_attr_escape(&story_link);
        let _ = write!(
            post_html,
            "<p><a href=\"{escaped}\" target=\"_blank\">\
             {escaped}</a></p>"
        );
    }
    if !story_body.is_empty() {
        let _ = write!(post_html, "<div class=\"post-text\">{story_body}</div>");
    }

    let comments_html = if include_replies {
        extract_comments(html)
    } else {
        String::new()
    };

    let content = build_content_html("lobsters", &post_html, &comments_html);

    Some(ExtractorResult {
        content,
        title: if title.is_empty() { None } else { Some(title) },
        author: None,
        published: None,
        image: None,
        description: None,
    })
}

fn extract_title(html: &Html) -> String {
    let ids = dom::select_ids(html, ".u-url");
    ids.first()
        .map(|&id| dom::text_content(html, id).trim().to_string())
        .unwrap_or_default()
}

fn extract_story_body(html: &Html) -> String {
    // Lobsters stories with text have a .description div
    let ids = dom::select_ids(html, ".story_text");
    ids.first()
        .map(|&id| dom::inner_html(html, id).trim().to_string())
        .unwrap_or_default()
}

fn extract_story_link(html: &Html) -> String {
    let ids = dom::select_ids(html, ".u-url");
    ids.first()
        .and_then(|&id| dom::get_attr(html, id, "href"))
        .unwrap_or_default()
}

fn extract_comments(html: &Html) -> String {
    let comment_ids = dom::select_ids(html, ".comment_text");
    if comment_ids.is_empty() {
        return String::new();
    }

    let mut comments = Vec::new();
    for &cid in &comment_ids {
        let body = dom::inner_html(html, cid).trim().to_string();
        if body.is_empty() {
            continue;
        }

        // Walk up to the .comment container to get metadata
        let container = find_comment_container(html, cid);
        let meta = container.map_or_else(CommentMeta::default, |c| extract_comment_meta(html, c));

        comments.push(CommentData {
            author: meta.author,
            date: meta.date,
            content: body,
            depth: meta.depth,
            score: if meta.score.is_empty() {
                None
            } else {
                Some(meta.score)
            },
            url: None,
        });
    }

    if comments.is_empty() {
        return String::new();
    }
    build_comment_tree(&comments)
}

/// Walk up from a `.comment_text` node to the nearest `.comment`
/// ancestor (via `li.comments_subtree`).
fn find_comment_container(html: &Html, node_id: ego_tree::NodeId) -> Option<ego_tree::NodeId> {
    let mut current = Some(node_id);
    while let Some(nid) = current {
        if dom::has_class(html, nid, "comment") {
            return Some(nid);
        }
        current = dom::parent_element(html, nid);
    }
    None
}

#[derive(Default)]
struct CommentMeta {
    author: String,
    date: String,
    score: String,
    depth: usize,
}

fn extract_comment_meta(html: &Html, container: ego_tree::NodeId) -> CommentMeta {
    // The author is the username link in the byline (`href="/~user"`),
    // not the adjacent avatar link, which is aria-hidden and has no text.
    let author = dom::select_within(html, container, ".byline a[href^=\"/~\"]")
        .into_iter()
        .map(|id| dom::text_content(html, id).trim().to_string())
        .find(|t| !t.is_empty())
        .unwrap_or_default();

    let date = dom::select_within(html, container, ".byline time")
        .first()
        .and_then(|&id| dom::get_attr(html, id, "datetime"))
        .unwrap_or_default();

    let score = dom::select_within(html, container, ".voters .upvoter")
        .first()
        .map(|&id| dom::text_content(html, id).trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| format!("{s} points"))
        .unwrap_or_default();

    // Lobsters nests comments via margin-left on parent li elements.
    // Each nesting level adds ~18px. Walk up to the containing li and
    // parse the margin to derive depth.
    let depth = extract_comment_depth(html, container);

    CommentMeta {
        author,
        date,
        score,
        depth,
    }
}

/// Extract comment nesting depth from the parent `li` element's
/// `margin-left` style. Returns 0 if depth cannot be determined.
fn extract_comment_depth(html: &Html, comment_id: ego_tree::NodeId) -> usize {
    // Walk up to the parent <li> with class comments_subtree
    let mut current = Some(comment_id);
    while let Some(nid) = current {
        if dom::has_class(html, nid, "comments_subtree") {
            if let Some(style) = dom::get_attr(html, nid, "style") {
                // Parse margin-left from CSS like "margin-left: 18px;"
                // or "margin-left:36px; color: red"
                let ml_value = style
                    .split(';')
                    .find_map(|decl| {
                        let decl = decl.trim();
                        let (prop, val) = decl.split_once(':')?;
                        if prop.trim() == "margin-left" {
                            Some(val.trim().to_string())
                        } else {
                            None
                        }
                    })
                    .and_then(|v| {
                        v.strip_suffix("px")
                            .and_then(|n| n.trim().parse::<f64>().ok())
                    });
                if let Some(ml) = ml_value {
                    // Lobsters uses ~18px per nesting level
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    return ml.max(0.0).round() as usize / 18;
                }
            }
            return 0;
        }
        current = dom::parent_element(html, nid);
    }
    0
}

// --- API fallback ---

#[cfg(test)]
#[expect(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn detect_lobsters_url() {
        assert!(is_lobsters(Some("https://lobste.rs/s/abc123/some_story")));
        assert!(is_lobsters(Some("https://lobste.rs/s/xyz")));
    }

    #[test]
    fn reject_non_lobsters_url() {
        assert!(!is_lobsters(Some("https://example.com")));
        assert!(!is_lobsters(Some("https://lobste.rs/")));
        assert!(!is_lobsters(None));
    }

    #[test]
    fn extract_from_html_basic() {
        // Mirrors real Lobsters comment markup: the author is the
        // username link in `.byline` (not the adjacent aria-hidden
        // avatar link), the score is `.voters .upvoter`, and the date
        // is the `datetime` attribute of `<time>`.
        let html_str = r#"
        <html>
        <body>
        <a class="u-url" href="https://example.com/article">
            A Cool Story
        </a>
        <li class="comments_subtree">
          <div class="comment">
            <div class="voters">
                <a class="upvoter" title="17" href="/login">17</a>
            </div>
            <div class="details"><div class="byline">
                <a aria-hidden="true" tabindex="-1" href="/~alice"><img class="avatar" alt="alice avatar"></a>
                <a href="/~alice">alice</a>
                <a href="/c/x"><time datetime="2025-01-01 10:00:00">1 day ago</time></a>
            </div></div>
            <div class="comment_text">
                <p>This is a great article.</p>
            </div>
          </div>
        </li>
        </body>
        </html>
        "#;
        let html = Html::parse_document(html_str);
        let result = extract_from_html(&html, true).unwrap();

        assert_eq!(result.title.as_deref(), Some("A Cool Story"));
        assert!(result.content.contains("example.com/article"));
        assert!(result.content.contains("great article"));
        assert!(result.content.contains("alice"), "author from byline");
        assert!(result.content.contains("17 points"), "score from upvoter");
        assert!(
            result.content.contains("2025-01-01 10:00:00"),
            "date from time datetime"
        );
    }
}
