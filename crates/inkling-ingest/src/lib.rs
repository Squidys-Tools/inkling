//! Untrusted web content ingestion, `ammonia`-backed HTML sanitization,
//! declarative multi-provider URL classification, and article metadata extraction.

pub mod book;
pub mod extract;
pub mod providers;
pub mod sanitize;
pub mod x_post;

pub use book::{PageBook, is_cover_shape, isbn_in_link, normalize_isbn, open_library_cover_url};
pub use extract::{
    ExtractedDocument, MAX_HTML_BYTES, extract_document, extract_document_with_limit,
};
pub use providers::{classify_url, is_allowed_embed_url};
pub use sanitize::{has_forbidden_uri_scheme, sanitize_article_html};
pub use x_post::{XPost, XPostLink, parse_x_post, read_x_post, x_post_oembed_url};
