/// Options for configuring the decruft extraction pipeline.
#[derive(Debug, Clone, Default)]
pub struct DecruftOptions {
    /// URL of the page being parsed (for resolving relative URLs).
    pub url: Option<String>,
    /// Include what was removed, and why, in the result.
    pub debug: bool,
}

/// Result of the decruft extraction pipeline.
#[derive(Debug, Clone)]
pub struct DecruftResult {
    /// Cleaned HTML content.
    pub content: String,
    /// Page title.
    pub title: Option<String>,
    /// Page description.
    pub description: Option<String>,
    /// Primary image URL.
    pub image: Option<String>,
    /// Publication date.
    pub published: Option<String>,
    /// Author name.
    pub author: Option<String>,
    /// Word count of extracted content.
    pub word_count: usize,
    /// Which site-specific extractor produced this result (if any).
    pub extractor_type: Option<&'static str>,
    /// Debug information (only present when debug mode is enabled).
    pub debug: Option<DebugInfo>,
}

/// Debug information about the extraction process.
#[derive(Debug, Clone)]
pub struct DebugInfo {
    /// CSS selector path of the chosen content element.
    pub content_selector: String,
    /// List of elements that were removed.
    pub removals: Vec<Removal>,
}

/// A record of a removed element.
#[derive(Debug, Clone)]
pub struct Removal {
    pub reason: String,
    pub text: String,
}

/// What the page says about itself.
#[derive(Debug, Clone, Default)]
pub(crate) struct Metadata {
    pub title: Option<String>,
    pub description: Option<String>,
    pub image: Option<String>,
    pub published: Option<String>,
    pub author: Option<String>,
}
