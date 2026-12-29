use crate::model::{BookmarkSource, ParsedBookmark};
use inkling_core::parse_safe_http_url;

/// Parses CSV exports from Pocket, Raindrop, Instapaper, Readwise, or generic CSV tables.
#[must_use]
pub fn parse_csv(input: &str) -> (BookmarkSource, Vec<ParsedBookmark>) {
    parse_csv_with_limit(input, crate::MAX_IMPORT_BYTES, crate::MAX_IMPORT_ENTRIES)
}

#[derive(Debug, Clone, Copy)]
struct CsvColumns {
    url: usize,
    title: Option<usize>,
    tags: Option<usize>,
    folder: Option<usize>,
    note: Option<usize>,
    time: Option<usize>,
}

impl CsvColumns {
    fn from_header(cols: &[String]) -> Option<Self> {
        let url = cols
            .iter()
            .position(|c| matches!(c.as_str(), "url" | "link" | "href"))?;
        Some(Self {
            url,
            title: cols
                .iter()
                .position(|c| matches!(c.as_str(), "title" | "name")),
            tags: cols
                .iter()
                .position(|c| matches!(c.as_str(), "tags" | "tag")),
            folder: cols
                .iter()
                .position(|c| matches!(c.as_str(), "folder" | "collection" | "category")),
            note: cols.iter().position(|c| {
                matches!(c.as_str(), "note" | "excerpt" | "description" | "selection")
            }),
            time: cols.iter().position(|c| {
                matches!(
                    c.as_str(),
                    "time_added" | "timestamp" | "created" | "saved_at"
                )
            }),
        })
    }

    fn parse_row(self, row: &[std::borrow::Cow<'_, str>]) -> Option<ParsedBookmark> {
        let raw_url = row.get(self.url).map(AsRef::as_ref)?;
        if !crate::is_safe_http_scheme_candidate(raw_url) {
            return None;
        }
        let url = parse_safe_http_url(raw_url).ok()?;
        let title = self
            .title
            .and_then(|i| row.get(i))
            .and_then(|s| non_empty(s));
        let note = self
            .note
            .and_then(|i| row.get(i))
            .and_then(|s| non_empty(s));
        let tags = self.tags.and_then(|i| row.get(i)).map_or_default(|raw| {
            raw.split(['|', ','])
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_owned)
                .collect()
        });
        let folder = self.folder.and_then(|i| row.get(i)).map_or_default(|raw| {
            raw.split('/')
                .map(str::trim)
                .filter(|f| !f.is_empty() && !crate::is_root_folder(f))
                .map(str::to_owned)
                .collect()
        });
        let saved_at_ms = self
            .time
            .and_then(|i| row.get(i))
            .and_then(|raw| saved_time(raw));

        Some(ParsedBookmark {
            url: url.into(),
            title,
            saved_at_ms,
            tags,
            folder,
            note,
        })
    }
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
    let mut parser = CsvRowParser::new(cleaned);
    let mut row_buf: Vec<std::borrow::Cow<'_, str>> = Vec::with_capacity(16);
    if !parser.next_row(&mut row_buf) {
        return (BookmarkSource::Csv, Vec::new());
    }
    let cols: Vec<String> = row_buf
        .iter()
        .map(|h| h.trim().trim_start_matches('\u{feff}').to_ascii_lowercase())
        .collect();
    let Some(schema) = CsvColumns::from_header(&cols) else {
        return (BookmarkSource::Csv, Vec::new());
    };

    let source = detect_csv_source(&cols);
    let estimated_rows = (cleaned.len() / 64).min(max_entries);
    let mut out = Vec::with_capacity(estimated_rows);
    let mut seen_rows = 1_usize;
    while seen_rows < row_cap && out.len() < max_entries && parser.next_row(&mut row_buf) {
        seen_rows += 1;
        if let Some(bookmark) = schema.parse_row(&row_buf) {
            out.push(bookmark);
        }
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

/// A time as apps write it: Unix seconds or milliseconds, or an ISO 8601 date (Raindrop).
fn saved_time(raw: &str) -> Option<i64> {
    let raw = raw.trim();
    if let Ok(n) = raw.parse::<i64>() {
        return Some(if n > 1_000_000_000_000 {
            n
        } else {
            n.saturating_mul(1_000)
        });
    }
    let number = |from: usize, len: usize| raw.get(from..from + len)?.parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 2)?, number(8, 2)?);
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Days since 1970-01-01, counting years from March so that leap days come last.
    let y = if month <= 2 { year - 1 } else { year };
    let year_of_era = y % 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = y / 400 * 146_097 + day_of_era - 719_468;
    let seconds = number(11, 2).unwrap_or(0) * 3_600
        + number(14, 2).unwrap_or(0) * 60
        + number(17, 2).unwrap_or(0);
    Some((days * 86_400 + seconds) * 1_000)
}

fn non_empty(s: &str) -> Option<String> {
    let trimmed = s.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Zero-copy streaming RFC-4180 CSV row parser borrowing unquoted and single-slice fields directly.
struct CsvRowParser<'a> {
    input: &'a str,
    pos: usize,
}

impl<'a> CsvRowParser<'a> {
    const fn new(input: &'a str) -> Self {
        Self { input, pos: 0 }
    }

    fn next_row(&mut self, row: &mut Vec<std::borrow::Cow<'a, str>>) -> bool {
        let bytes = self.input.as_bytes();
        while self.pos < bytes.len() {
            row.clear();
            loop {
                let field = self.parse_field();
                row.push(field);
                if self.pos >= bytes.len() {
                    break;
                }
                match bytes[self.pos] {
                    b',' => {
                        self.pos += 1;
                    }
                    b'\r' => {
                        self.pos += 1;
                        if self.pos < bytes.len() && bytes[self.pos] == b'\n' {
                            self.pos += 1;
                        }
                        break;
                    }
                    b'\n' => {
                        self.pos += 1;
                        break;
                    }
                    _ => break,
                }
            }
            if row.iter().any(|c| !c.trim().is_empty()) {
                return true;
            }
        }
        false
    }

    fn parse_field(&mut self) -> std::borrow::Cow<'a, str> {
        let bytes = self.input.as_bytes();
        if self.pos < bytes.len() && bytes[self.pos] == b'"' {
            self.pos += 1;
            let start = self.pos;
            let mut has_escaped_quote = false;
            while self.pos < bytes.len() {
                if bytes[self.pos] == b'"' {
                    if self.pos + 1 < bytes.len() && bytes[self.pos + 1] == b'"' {
                        has_escaped_quote = true;
                        self.pos += 2;
                        continue;
                    }
                    let end = self.pos;
                    self.pos += 1;
                    let slice = &self.input[start..end];
                    return if has_escaped_quote {
                        std::borrow::Cow::Owned(slice.replace("\"\"", "\""))
                    } else {
                        std::borrow::Cow::Borrowed(slice)
                    };
                }
                self.pos += 1;
            }
            let slice = &self.input[start..self.pos];
            return if has_escaped_quote {
                std::borrow::Cow::Owned(slice.replace("\"\"", "\""))
            } else {
                std::borrow::Cow::Borrowed(slice)
            };
        }
        let start = self.pos;
        while self.pos < bytes.len() && !matches!(bytes[self.pos], b',' | b'\n' | b'\r') {
            self.pos += 1;
        }
        std::borrow::Cow::Borrowed(&self.input[start..self.pos])
    }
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
