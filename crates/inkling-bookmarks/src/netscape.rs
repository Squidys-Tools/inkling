use crate::model::ParsedBookmark;
use inkling_core::parse_safe_http_url;
use scraper::{ElementRef, Html, Selector};
use std::collections::HashSet;
use std::sync::LazyLock;

const MAX_INITIAL_CAPACITY: usize = 65_536;
static ANCHOR_HREF_SELECTOR: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("static CSS selector a[href] is valid"));

/// Estimates the number of anchor `href=` attributes in a Netscape HTML export
/// using a single zero-allocation byte scan so output buffers can be preallocated.
#[must_use]
fn estimate_netscape_anchor_count(html: &str) -> usize {
    const NEEDLE: &[u8; 5] = b"href=";
    html.as_bytes()
        .windows(NEEDLE.len())
        .filter(|window| window.eq_ignore_ascii_case(NEEDLE))
        .count()
        .min(MAX_INITIAL_CAPACITY)
}

/// Parses Netscape Bookmark File Format HTML (Chrome, Firefox, Safari, Arc, Brave, Pocket HTML).
#[must_use]
pub fn parse_netscape_html(html: &str) -> Vec<ParsedBookmark> {
    parse_netscape_html_with_limit(html, crate::MAX_IMPORT_BYTES, crate::MAX_IMPORT_ENTRIES)
}

/// Parses Netscape Bookmark File Format HTML with explicit byte-size and entry-count caps.
#[must_use]
pub fn parse_netscape_html_with_limit(
    html: &str,
    max_bytes: usize,
    max_entries: usize,
) -> Vec<ParsedBookmark> {
    if html.len() > max_bytes || max_entries == 0 {
        return Vec::new();
    }
    let doc = Html::parse_document(html);
    let estimated = estimate_netscape_anchor_count(html).min(max_entries);
    let mut out = Vec::with_capacity(estimated);
    let mut seen: HashSet<String> = HashSet::with_capacity(estimated);
    for el in doc.select(&ANCHOR_HREF_SELECTOR) {
        if out.len() >= max_entries {
            break;
        }
        let Some(href) = el.value().attr("href").map(str::trim) else {
            continue;
        };
        if !crate::is_safe_http_scheme_candidate(href) || seen.contains(href) {
            continue;
        }
        let Ok(url) = parse_safe_http_url(href) else {
            continue;
        };
        if seen.contains(url.as_str()) {
            continue;
        }
        let normalized: String = url.into();
        seen.insert(normalized.clone());
        let title_raw: String = el.text().collect();
        let title = if title_raw.trim().is_empty() {
            None
        } else {
            clean_opt(&decode_html_entities(&title_raw))
        };
        let saved_at_ms = el
            .value()
            .attr("add_date")
            .and_then(|v| v.trim().parse::<i64>().ok())
            .map(|secs| {
                if secs > 1_000_000_000_000 {
                    secs
                } else {
                    secs.saturating_mul(1_000)
                }
            });
        let tags = el.value().attr("tags").map_or_default(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(decode_html_entities)
                .filter(|s| !s.is_empty())
                .collect()
        });

        out.push(ParsedBookmark {
            url: normalized,
            title,
            saved_at_ms,
            tags,
            folder: folder_path(el),
            note: description(el),
        });
    }
    out
}

/// The folders `link` is filed in, outermost first. Each `<DL>` around it is named by the
/// `<H3>` written before it.
fn folder_path(link: ElementRef<'_>) -> Vec<String> {
    let mut folders: Vec<String> = link
        .ancestors()
        .filter_map(ElementRef::wrap)
        .filter(|el| el.value().name() == "dl")
        .filter_map(heading_of)
        .filter_map(|heading| {
            let attrs = heading.value();
            let name = clean_opt(&decode_html_entities(&heading.text().collect::<String>()))?;
            let root = attrs.attr("personal_toolbar_folder").is_some()
                || attrs.attr("unfiled_bookmarks_folder").is_some()
                || crate::is_root_folder(&name);
            (!root).then_some(name)
        })
        .collect();
    folders.reverse();
    folders
}

/// The `<H3>` naming the folder whose list is `list`.
fn heading_of(list: ElementRef<'_>) -> Option<ElementRef<'_>> {
    let before = |el: ElementRef<'_>| {
        el.prev_siblings()
            .filter_map(ElementRef::wrap)
            .take_while(|sibling| sibling.value().name() != "dl")
            .find_map(|sibling| {
                if sibling.value().name() == "h3" {
                    Some(sibling.id())
                } else {
                    sibling
                        .children()
                        .filter_map(ElementRef::wrap)
                        .find(|child| child.value().name() == "h3")
                        .map(|child| child.id())
                }
            })
    };
    // A folder with a description has its list inside that `<DD>`.
    let id = before(list).or_else(|| {
        let parent = ElementRef::wrap(list.parent()?)?;
        (parent.value().name() == "dd").then(|| before(parent))?
    })?;
    list.tree().get(id).and_then(ElementRef::wrap)
}

/// What is written under `link`, in the `<DD>` that follows it.
fn description(link: ElementRef<'_>) -> Option<String> {
    let entry = ElementRef::wrap(link.parent()?).filter(|el| el.value().name() == "dt")?;
    let below = entry.next_siblings().find_map(ElementRef::wrap)?;
    if below.value().name() != "dd" {
        return None;
    }
    let mut words = String::new();
    for child in below.children() {
        match ElementRef::wrap(child) {
            Some(el) if matches!(el.value().name(), "dl" | "dt" | "h3") => break,
            Some(el) => words.extend(el.text()),
            None => words.push_str(child.value().as_text().map_or("", |text| &**text)),
        }
    }
    clean_opt(&decode_html_entities(&words))
}

/// Decodes common HTML entities (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&#39;`, `&apos;`, `&#x27;`)
/// in a single linear pass, including double-encoded titles produced by legacy bookmark exporters.
#[must_use]
pub fn decode_html_entities(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let Some(first_amp) = bytes.iter().position(|&b| b == b'&') else {
        return raw.to_owned();
    };
    let mut out = String::with_capacity(raw.len());
    out.push_str(&raw[..first_amp]);
    let mut i = first_amp;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            let rest = &raw[i..];
            if let Some((ch, consumed)) = decode_entity_prefix(rest) {
                out.push(ch);
                i += consumed;
                continue;
            }
            if let Some(next_amp) = bytes[i + 1..].iter().position(|&b| b == b'&') {
                out.push_str(&raw[i..=i + next_amp]);
                i += 1 + next_amp;
            } else {
                out.push_str(rest);
                break;
            }
        } else if let Some(next_amp) = bytes[i..].iter().position(|&b| b == b'&') {
            out.push_str(&raw[i..i + next_amp]);
            i += next_amp;
        } else {
            out.push_str(&raw[i..]);
            break;
        }
    }
    out
}

#[inline]
fn decode_entity_prefix(rest: &str) -> Option<(char, usize)> {
    if rest.starts_with("&amp;") {
        Some(('&', 5))
    } else if rest.starts_with("&lt;") {
        Some(('<', 4))
    } else if rest.starts_with("&gt;") {
        Some(('>', 4))
    } else if rest.starts_with("&quot;") {
        Some(('"', 6))
    } else if rest.starts_with("&#39;") {
        Some(('\'', 5))
    } else if rest.starts_with("&apos;") || rest.starts_with("&#x27;") || rest.starts_with("&#X27;")
    {
        Some(('\'', 6))
    } else {
        None
    }
}

fn clean_opt(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    #[test]
    fn decodes_common_html_entities_in_netscape_titles() {
        assert_eq!(decode_html_entities("Plain Title"), "Plain Title");
        assert_eq!(
            decode_html_entities("Rust &amp; C++ &lt;Guide&gt; &quot;2026&quot; &#39;ok&#39;"),
            "Rust & C++ <Guide> \"2026\" 'ok'"
        );

        let html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
        <DL><p>
          <DT><A HREF="https://example.com/a">R&amp;D &quot;Notes&quot; &lt;1&gt; &#39;draft&#39;</A>
          <DT><A HREF="https://example.com/b">Double &amp;amp; &amp;quot;Encoded&amp;quot; &amp;#39;Title&amp;#39;</A>
        </DL>"#;
        let parsed = parse_netscape_html(html);
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            parsed[0].title.as_deref(),
            Some("R&D \"Notes\" <1> 'draft'")
        );
        assert_eq!(
            parsed[1].title.as_deref(),
            Some("Double & \"Encoded\" 'Title'")
        );
    }

    #[test]
    fn skips_empty_href_and_duplicate_netscape_bookmarks() {
        let html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
        <DL><p>
          <DT><A HREF="">Empty</A>
          <DT><A HREF="   ">Whitespace</A>
          <DT><A HREF="https://example.com">Primary</A>
          <DT><A HREF="https://example.com/">Exact Normalized Duplicate</A>
          <DT><A HREF="https://EXAMPLE.COM/">Duplicate Variant</A>
          <DT><A HREF="https://example.org/guide">Guide</A>
        </DL>"#;
        let parsed = parse_netscape_html(html);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].url, "https://example.com/");
        assert_eq!(parsed[0].title.as_deref(), Some("Primary"));
        assert_eq!(parsed[1].url, "https://example.org/guide");
    }

    #[test]
    fn estimates_anchor_capacity_and_parses_many_netscape_bookmarks() {
        assert_eq!(estimate_netscape_anchor_count(""), 0);
        assert_eq!(
            estimate_netscape_anchor_count(
                r#"<A HREF="https://a.example"><a href="https://b.example">"#
            ),
            2
        );

        let mut html = String::from("<!DOCTYPE NETSCAPE-Bookmark-file-1><DL><p>\n");
        for i in 0..64 {
            let _ = writeln!(
                html,
                "<DT><A HREF=\"https://example.com/item/{i}\">Item {i}</A>"
            );
        }
        html.push_str("</DL>");

        assert_eq!(estimate_netscape_anchor_count(&html), 64);
        let parsed = parse_netscape_html(&html);
        assert_eq!(parsed.len(), 64);
        assert_eq!(parsed[0].url, "https://example.com/item/0");
        assert_eq!(parsed[63].title.as_deref(), Some("Item 63"));
    }
}
