//! Untrusted web content ingestion, `ammonia`-backed HTML sanitization,
//! embed allowlisting, URL classification, and article metadata extraction.

pub mod extract;
pub mod sanitize;

pub use extract::{ExtractedDocument, classify_url, extract_document};
pub use sanitize::{is_allowed_embed_url, sanitize_article_html};
