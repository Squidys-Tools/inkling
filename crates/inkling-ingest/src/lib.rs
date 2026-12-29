//! Untrusted web content ingestion, `ammonia`-backed HTML sanitization,
//! declarative multi-provider URL classification, and article metadata extraction.

pub mod book;
pub mod extract;
pub mod providers;
pub mod reader_markdown;
pub mod sanitize;
pub mod x_post;
pub mod x_post_page;

pub use book::{PageBook, is_cover_shape, isbn_in_link, normalize_isbn, open_library_cover_url};
pub use extract::{
    ExtractedDocument, MAX_HTML_BYTES, extract_document, extract_document_with_limit,
};
pub use providers::{classify_url, is_allowed_embed_url};
pub use reader_markdown::{article_image_urls, formatted_article};
pub use sanitize::{has_forbidden_uri_scheme, sanitize_article_html};
pub use x_post::{XPost, XPostLink, parse_x_post, read_x_post, x_post_oembed_url};
pub use x_post_page::{
    X_PAGE_USER_AGENT, XLink, XPicture, XPictureKind, XPollChoice, XPostPage, XQuote,
    read_x_post_page, x_post_page_urls,
};
