use scraper::Html;

use crate::dom;

use super::ExtractorResult;
use super::comments::{CommentData, build_comment_tree, build_content_html};

/// Detect whether this page is a Stack Overflow or Stack Exchange page.
#[must_use]
pub fn is_stackoverflow(url: Option<&str>) -> bool {
    let Some(u) = url else { return false };
    u.contains("stackoverflow.com/questions/")
        || (u.contains("stackexchange.com/questions/") && u.contains(".stackexchange.com"))
        || is_known_se_site(u)
}

/// Known Stack Exchange network sites with custom domains.
fn is_known_se_site(url: &str) -> bool {
    let se_domains = [
        "serverfault.com/questions/",
        "superuser.com/questions/",
        "askubuntu.com/questions/",
        "mathoverflow.net/questions/",
    ];
    se_domains.iter().any(|d| url.contains(d))
}

/// Extract content from a Stack Overflow/Stack Exchange page.
///
/// When `include_replies` is false, answers are omitted.
#[must_use]
pub fn extract_stackoverflow(
    html: &Html,
    url: Option<&str>,
    include_replies: bool,
) -> Option<ExtractorResult> {
    if !is_stackoverflow(url) {
        return None;
    }

    extract_from_html(html, include_replies)
}

fn extract_from_html(html: &Html, include_replies: bool) -> Option<ExtractorResult> {
    let title = extract_title(html);
    let question_body = extract_question_body(html);

    if question_body.is_empty() {
        return None;
    }

    let author = extract_question_author(html);
    let answers_html = if include_replies {
        extract_answers(html)
    } else {
        String::new()
    };

    let content = build_content_html("stackoverflow", &question_body, &answers_html);
    Some(ExtractorResult {
        content,
        title: if title.is_empty() { None } else { Some(title) },
        author: if author.is_empty() {
            None
        } else {
            Some(author)
        },
        published: None,
        image: None,
        description: None,
    })
}

fn extract_title(html: &Html) -> String {
    let ids = dom::select_ids(html, "#question-header h1");
    ids.first()
        .map(|&id| dom::text_content(html, id).trim().to_string())
        .unwrap_or_default()
}

fn extract_question_body(html: &Html) -> String {
    let ids = dom::select_ids(html, ".question .js-post-body");
    ids.first()
        .map(|&id| dom::inner_html(html, id).trim().to_string())
        .unwrap_or_default()
}

fn extract_question_author(html: &Html) -> String {
    let ids = dom::select_ids(html, ".question .user-details a");
    ids.last()
        .map(|&id| dom::text_content(html, id).trim().to_string())
        .unwrap_or_default()
}

fn extract_answers(html: &Html) -> String {
    let answer_ids = dom::select_ids(html, ".answer");
    if answer_ids.is_empty() {
        return String::new();
    }

    let mut comments = Vec::new();
    for &aid in &answer_ids {
        let vote_count = extract_vote_count(html, aid);
        let accepted = is_accepted_answer(html, aid);
        let author = extract_answer_author(html, aid);

        let body_ids = dom::select_within(html, aid, ".js-post-body");
        let body = body_ids
            .first()
            .map(|&id| dom::inner_html(html, id).trim().to_string())
            .unwrap_or_default();

        if body.is_empty() {
            continue;
        }

        let mut score_parts = Vec::new();
        score_parts.push(format!("{vote_count} votes"));
        if accepted {
            score_parts.push("accepted".to_string());
        }

        comments.push(CommentData {
            author,
            date: String::new(),
            content: body,
            depth: 0,
            score: Some(score_parts.join(", ")),
            url: None,
        });
    }

    if comments.is_empty() {
        return String::new();
    }
    build_comment_tree(&comments)
}

fn extract_vote_count(html: &Html, container: ego_tree::NodeId) -> String {
    let ids = dom::select_within(html, container, ".js-vote-count");
    ids.first().map_or_else(
        || "0".to_string(),
        |&id| dom::text_content(html, id).trim().to_string(),
    )
}

fn is_accepted_answer(html: &Html, answer_id: ego_tree::NodeId) -> bool {
    dom::has_class(html, answer_id, "accepted-answer")
}

fn extract_answer_author(html: &Html, answer_id: ego_tree::NodeId) -> String {
    let ids = dom::select_within(html, answer_id, ".user-details a");
    ids.last()
        .map(|&id| dom::text_content(html, id).trim().to_string())
        .unwrap_or_default()
}

// --- API fallback ---

#[cfg(test)]
#[expect(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn detect_stackoverflow_url() {
        assert!(is_stackoverflow(Some(
            "https://stackoverflow.com/questions/12345/how-to-foo"
        )));
        assert!(is_stackoverflow(Some(
            "https://gaming.stackexchange.com/questions/999/bar"
        )));
        assert!(is_stackoverflow(Some(
            "https://serverfault.com/questions/42/baz"
        )));
    }

    #[test]
    fn reject_non_stackoverflow_url() {
        assert!(!is_stackoverflow(Some("https://example.com")));
        assert!(!is_stackoverflow(Some(
            "https://stackoverflow.com/users/123"
        )));
        assert!(!is_stackoverflow(None));
    }

    #[test]
    fn extract_from_html_basic() {
        let html_str = r#"
        <html>
        <body>
        <div id="question-header"><h1>How to foo?</h1></div>
        <div class="question">
            <div class="js-vote-count">42</div>
            <div class="js-post-body">
                <p>I want to know how to foo.</p>
            </div>
            <div class="user-details">
                <a href="/users/1/alice">Alice</a>
            </div>
        </div>
        <div class="answer accepted-answer">
            <div class="js-vote-count">10</div>
            <div class="js-post-body">
                <p>You can foo by doing bar.</p>
            </div>
            <div class="user-details">
                <a href="/users/2/bob">Bob</a>
            </div>
        </div>
        </body>
        </html>
        "#;
        let html = Html::parse_document(html_str);
        let result = extract_from_html(&html, true).unwrap();

        assert_eq!(result.title.as_deref(), Some("How to foo?"));
        assert_eq!(result.author.as_deref(), Some("Alice"));
        assert!(result.content.contains("how to foo"));
        assert!(result.content.contains("foo by doing bar"));
        assert!(result.content.contains("Comments"));
    }

    #[test]
    fn extract_from_html_no_answers() {
        let html_str = r#"
        <html>
        <body>
        <div id="question-header"><h1>Unanswered</h1></div>
        <div class="question">
            <div class="js-post-body">
                <p>Some question text here.</p>
            </div>
        </div>
        </body>
        </html>
        "#;
        let html = Html::parse_document(html_str);
        let result = extract_from_html(&html, true).unwrap();

        assert_eq!(result.title.as_deref(), Some("Unanswered"));
        assert!(result.content.contains("question text"));
        assert!(!result.content.contains("Comments"));
    }
}
