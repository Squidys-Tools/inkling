//! Shared foundational utilities for inkling Rust crates:
//! strict asset path containment, SSRF-safe URL guards, time-ordered IDs,
//! sliding-window rate limiting, and structured tracing setup.

pub mod ids;
pub mod logging;
pub mod paths;
pub mod rate_limit;
pub mod url_guard;
pub mod url_key;

pub use ids::{new_id, now_millis, random_alphanumeric_token};
pub use paths::{LibraryPaths, PathError, app_data_dir, default_library_dir, earlier_app_library};
pub use rate_limit::{DEFAULT_MAX_TRACKED_KEYS, SlidingWindowLimiter};
pub use url_guard::{UrlError, display_source_label, is_safe_fetch_ip, parse_safe_http_url};
pub use url_key::url_key;

pub mod text;
