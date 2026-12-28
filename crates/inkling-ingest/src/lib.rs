//! Untrusted web content ingestion, `ammonia`-backed HTML sanitization,
//! declarative multi-provider URL classification, and article metadata extraction.

pub mod extract;
pub mod providers;
pub mod sanitize;

pub use extract::{
    ExtractedDocument, MAX_HTML_BYTES, extract_document, extract_document_with_limit,
};
pub use providers::{classify_url, is_allowed_embed_url};
pub use sanitize::{has_forbidden_uri_scheme, sanitize_article_html};
