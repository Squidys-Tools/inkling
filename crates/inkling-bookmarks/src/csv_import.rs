use crate::model::{BookmarkSource, ParsedBookmark};
use inkling_core::parse_safe_http_url;

/// Parses CSV exports from Pocket, Raindrop, Instapaper, Readwise, or generic CSV tables.
#[must_use]
pub fn parse_csv(input: &str) -> (BookmarkSource, Vec<ParsedBookmark>) {
    parse_csv_with_limit(input, crate::MAX_IMPORT_BYTES, crate::MAX_IMPORT_ENTRIES)
}

/// Parses CSV bookmark exports while enforcing explicit byte-size and entry-count caps.
#[must_use]
pub fn parse_csv_with_limit(
    input: &str,
    max_bytes: usize,
    max_entries: usize,
) -> (BookmarkSource, Vec<ParsedBookmark>) {
    if input.len() > max_bytes || max_entries == 0 {
        return (BookmarkSource::Csv, Vec::new());
    }
    let cleaned = input.strip_prefix('\u{feff}').unwrap_or(input);
    let row_cap = max_entries
        .saturating_mul(8)
        .max(1_024)
        .min(crate::MAX_IMPORT_ENTRIES.saturating_mul(4));
    let rows = split_csv_rows(cleaned, row_cap);
    let Some(header) = rows.first() else {
        return (BookmarkSource::Csv, Vec::new());
    };
    let cols: Vec<String> = header
        .iter()
        .map(|h| h.trim().trim_start_matches('\u{feff}').to_ascii_lowercase())
        .collect();

    let url_col = cols
        .iter()
        .position(|c| matches!(c.as_str(), "url" | "link" | "href"));
    let Some(url_idx) = url_col else {
        return (BookmarkSource::Csv, Vec::new());
    };
    let title_idx = cols
        .iter()
        .position(|c| matches!(c.as_str(), "title" | "name"));
    let tags_idx = cols
        .iter()
        .position(|c| matches!(c.as_str(), "tags" | "tag"));
    let folder_idx = cols
        .iter()
        .position(|c| matches!(c.as_str(), "folder" | "collection" | "category"));
    let note_idx = cols
        .iter()
        .position(|c| matches!(c.as_str(), "note" | "excerpt" | "description" | "selection"));
    let time_idx = cols.iter().position(|c| {
        matches!(
            c.as_str(),
            "time_added" | "timestamp" | "created" | "saved_at"
        )
    });

    let source = detect_csv_source(&cols);

    let mut out = Vec::new();
    for row in rows.iter().skip(1) {
        if out.len() >= max_entries {
            break;
        }
        let Some(raw_url) = row.get(url_idx).map(String::as_str) else {
            continue;
        };
        if !crate::is_safe_http_scheme_candidate(raw_url) {
            continue;
        }
        let Ok(url) = parse_safe_http_url(raw_url) else {
            continue;
        };
        let title = title_idx
            .and_then(|i| row.get(i))
            .and_then(|s| non_empty(s));
        let note = note_idx.and_then(|i| row.get(i)).and_then(|s| non_empty(s));
        let tags = tags_idx.and_then(|i| row.get(i)).map_or_default(|raw| {
            raw.split(['|', ','])
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_owned)
                .collect()
        });
        let folder = folder_idx.and_then(|i| row.get(i)).map_or_default(|raw| {
            raw.split('/')
                .map(str::trim)
                .filter(|f| !f.is_empty())
                .map(str::to_owned)
                .collect()
        });
        let saved_at_ms = time_idx
            .and_then(|i| row.get(i))
            .and_then(|raw| raw.trim().parse::<i64>().ok())
            .map(|n| {
                if n > 1_000_000_000_000 {
                    n
                } else {
                    n.saturating_mul(1_000)
                }
            });

        out.push(ParsedBookmark {
            url: url.into(),
            title,
            saved_at_ms,
            tags,
            folder,
            note,
        });
    }
    (source, out)
}

#[must_use]
fn detect_csv_source(cols: &[String]) -> BookmarkSource {
    if cols.iter().any(|c| c == "time_added") {
        BookmarkSource::Pocket
    } else if cols.iter().any(|c| c == "folder") && cols.iter().any(|c| c == "cover") {
        BookmarkSource::Raindrop
    } else if cols.iter().any(|c| c == "selection") {
        BookmarkSource::Instapaper
    } else if cols.iter().any(|c| c == "document_note") {
        BookmarkSource::Readwise
    } else {
        BookmarkSource::Csv
    }
}

fn non_empty(s: &str) -> Option<String> {
    let trimmed = s.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// RFC-4180 aware CSV parser supporting quoted commas, doubled quotes, and CRLF.
fn split_csv_rows(input: &str, max_rows: usize) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if rows.len() >= max_rows {
            return rows;
        }
        match ch {
            '"' if in_quotes => {
                if chars.peek() == Some(&'"') {
                    let _ = chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            }
            '"' if field.is_empty() => {
                in_quotes = true;
            }
            ',' if !in_quotes => {
                row.push(std::mem::take(&mut field));
            }
            '\n' if !in_quotes => {
                row.push(std::mem::take(&mut field));
                if row.iter().any(|c| !c.trim().is_empty()) {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
            }
            '\r' if !in_quotes => {}
            other => field.push(other),
        }
    }
    if rows.len() < max_rows && (!field.is_empty() || !row.is_empty()) {
        row.push(field);
        if row.iter().any(|c| !c.trim().is_empty()) {
            rows.push(row);
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_utf8_bom_on_plain_and_quoted_csv_headers() {
        let plain_bom = "\u{feff}url,title,tags\nhttps://rust-lang.org,Rust,lang\n";
        let (_, links) = parse_csv(plain_bom);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].url, "https://rust-lang.org/");
        assert_eq!(links[0].title.as_deref(), Some("Rust"));

        // Excel / Raindrop exports often place a UTF-8 BOM right before a quoted header.
        let quoted_bom = "\u{feff}\"url\",\"title\",\"time_added\"\n\"https://getinkling.dev\",\"Inkling\",1700000000\n";
        let (source, quoted_links) = parse_csv(quoted_bom);
        assert_eq!(source, BookmarkSource::Pocket);
        assert_eq!(quoted_links.len(), 1);
        assert_eq!(quoted_links[0].url, "https://getinkling.dev/");
        assert_eq!(quoted_links[0].title.as_deref(), Some("Inkling"));
    }
}
