//! Shared Rust web design system for Inkling's marketing site (`getinkling.dev`)
//! and future web surfaces, deriving palette tokens directly from `inkling-rune-kit`.

#![forbid(unsafe_code)]

pub mod components;
pub mod css;
pub mod icons;
pub mod layout;
pub mod markdown;
pub mod tokens;

pub use layout::{PageMeta, PageShell, render_page};
pub use markdown::render_markdown;
pub use maud::{Markup, PreEscaped, html};
pub use tokens::render_tokens_css;
