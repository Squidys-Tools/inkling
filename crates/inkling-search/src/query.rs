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
    let trimmed = raw.trim().trim_end_matches(['?', '.', ',', '!']).trim();
    let normalized = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = normalized.to_ascii_lowercase();
    let canonical = match lower.as_str() {
        "grey" => "gray",
        other => other,
    };
    let color_family = if instant {
        None
    } else {
        COLOR_FAMILIES
            .iter()
            .copied()
            .find(|&family| family == canonical)
    };
    ParsedQuery {
        raw: raw.to_owned(),
        normalized,
        color_family,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_british_grey_alias_and_strips_trailing_punctuation() {
        let grey = parse_query("grey", false);
        assert_eq!(grey.normalized, "grey");
        assert_eq!(grey.color_family, Some("gray"));

        let grey_punct = parse_query("  GREY?! ", false);
        assert_eq!(grey_punct.normalized, "GREY");
        assert_eq!(grey_punct.color_family, Some("gray"));

        let blue_punct = parse_query("blue.", false);
        assert_eq!(blue_punct.normalized, "blue");
        assert_eq!(blue_punct.color_family, Some("blue"));

        let phrase = parse_query("  rust   architecture?!  ", false);
        assert_eq!(phrase.normalized, "rust architecture");
        assert_eq!(phrase.color_family, None);

        let instant_grey = parse_query("grey!", true);
        assert_eq!(instant_grey.normalized, "grey");
        assert_eq!(instant_grey.color_family, None);

        let only_punct = parse_query("???...", false);
        assert_eq!(only_punct.normalized, "");
        assert_eq!(only_punct.color_family, None);
    }
}
