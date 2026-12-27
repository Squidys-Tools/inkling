/// Recognized color family keywords for visual color search.
pub const COLOR_FAMILIES: &[&str] = &[
    "red", "orange", "yellow", "green", "teal", "blue", "purple", "pink", "brown", "white", "gray",
    "black",
];

/// Maximum results returned on keystroke instant search (never triggers embeddings or color scans).
pub const INSTANT_SEARCH_LIMIT: u32 = 48;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedQuery {
    pub raw: String,
    pub normalized: String,
    pub color_family: Option<&'static str>,
}

/// Normalizes a user search string and detects single-word color queries.
#[must_use]
pub fn parse_query(raw: &str, instant: bool) -> ParsedQuery {
    let trimmed = raw.trim();
    let normalized = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = normalized.to_ascii_lowercase();
    let color_family = if instant {
        None
    } else {
        COLOR_FAMILIES
            .iter()
            .copied()
            .find(|&family| family == lower)
    };
    ParsedQuery {
        raw: raw.to_owned(),
        normalized,
        color_family,
    }
}
