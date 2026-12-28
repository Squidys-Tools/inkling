//! Platform detection, window chrome, and shortcut formatting.

pub mod chrome;

pub use chrome::{PlatformKind, current_platform, format_shortcut, window_chrome};
