//! Reusable editorial HTML components for Inkling web pages.

use maud::{Markup, html};

use crate::icons;

/// Renders a dark editorial page top banner with headline + italic serif accent.
#[must_use]
pub fn page_top(eyebrow: &str, title: &str, accent: &str, lead: &str) -> Markup {
    html! {
        section class="ink-page-top" {
            div class="ink-wrap" {
                span class="ink-eyebrow" { (eyebrow) }
                h1 class="ink-h1" { (title) " " em { (accent) } }
                p class="ink-lead" { (lead) }
            }
        }
    }
}

/// Renders an uppercase tracked section eyebrow.
#[must_use]
pub fn eyebrow(label: &str) -> Markup {
    html! { span class="ink-eyebrow" { (label) } }
}

/// Renders a standard feature or info card.
#[must_use]
pub fn info_card(tag: &str, title: &str, body: &str) -> Markup {
    html! {
        article class="ink-card" {
            span class="ink-eyebrow" { (tag) }
            h3 { (title) }
            p { (body) }
        }
    }
}

/// Renders a checklist item with a crisp SVG checkmark.
#[must_use]
pub fn check_item(text: &str) -> Markup {
    html! {
        li {
            (icons::check())
            span { (text) }
        }
    }
}
