//! About, Credits, Legal Index, Legal Document (with real build-time `inkling-bom` table), and 404.

use inkling_bom::BomDocument;
use inkling_site_content::REPOSITORY_URL;
use inkling_site_content::credits::IMAGE_CREDITS;
use inkling_site_content::legal::{LEGAL_DOCS, LegalDoc};
use inkling_web_ui::components::page_top;
use inkling_web_ui::{Markup, html, icons, render_markdown};

/// Renders `/about`.
#[must_use]
pub fn about_page() -> Markup {
    html! {
        (page_top(
            "About Inkling",
            "Software that stays",
            "out of the way.",
            "Inkling is an independent open-source project built for people who read, collect, and think across years — not feeds.",
        ))

        section class="ink-section ink-section-paper" {
            div class="ink-wrap ink-narrow ink-prose" {
                h2 { "Local ownership first" }
                p {
                    "Personal libraries outlive apps. Inkling stores everything you keep in a standard local SQLite database and plain asset files on your machine, with full export built in from day one."
                }
                h2 { "Built natively in Rust" }
                p {
                    "From HTML extraction, OCR, and FTS5/vector search to GPU-accelerated rendering and this website, Inkling is written in Rust so every keystroke, scroll, and search lands immediately."
                }
                div class="ink-cta-row" style="margin-top:28px;" {
                    a class="ink-btn ink-btn-primary" href="/download" { (icons::download()) "Download Inkling" }
                    a class="ink-btn ink-btn-secondary" href=(REPOSITORY_URL) rel="noreferrer" { "Contribute on GitHub" (icons::external()) }
                }
            }
        }
    }
}

/// Renders `/credits`.
#[must_use]
pub fn credits_page() -> Markup {
    html! {
        (page_top(
            "Attributions",
            "Image",
            "credits.",
            "Public-domain and CC0 imagery featured across Inkling’s sample library and website.",
        ))

        section class="ink-section ink-section-paper" {
            div class="ink-wrap" {
                div class="ink-table-wrap" {
                    table class="ink-table" {
                        thead {
                            tr {
                                th { "Title" }
                                th { "Creator" }
                                th { "License" }
                                th { "Source" }
                            }
                        }
                        tbody {
                            @for credit in IMAGE_CREDITS {
                                tr {
                                    td style="font-weight:600;" { (credit.title) }
                                    td { (credit.creator) }
                                    td { (credit.license) }
                                    td {
                                        a href=(format!("https://commons.wikimedia.org/wiki/File:{}", credit.source_file)) rel="noreferrer" {
                                            "Wikimedia Commons" (icons::external())
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Renders `/legal`.
#[must_use]
pub fn legal_index_page() -> Markup {
    html! {
        (page_top(
            "Legal",
            "Legal &",
            "policies.",
            "Plain-language summaries paired with the complete legal text for Inkling Cloud and open-source releases.",
        ))

        section class="ink-section ink-section-paper" {
            div class="ink-wrap ink-grid-3" {
                @for doc in LEGAL_DOCS {
                    article class="ink-card" {
                        h3 { (doc.label) }
                        p { (doc.summary) }
                        a class="ink-btn ink-btn-secondary" href=(doc.path) style="margin-top:auto;" {
                            "Read" (icons::arrow_right())
                        }
                    }
                }
            }
        }
    }
}

/// Renders `/legal/<slug>`, injecting the live `inkling-bom` SPDX component inventory
/// directly into `/legal/open-source`.
#[must_use]
pub fn legal_doc_page(doc: &LegalDoc, bom: Option<&BomDocument>) -> Markup {
    let cleaned_md = if bom.is_some() {
        doc.markdown.replace(
            "| **[Generated at release]** | | | |",
            "| *See live component inventory table below* | | | |",
        )
    } else {
        doc.markdown.to_owned()
    };

    html! {
        (page_top("Legal", doc.title, doc.accent, doc.summary))

        section class="ink-section ink-section-paper" {
            div class="ink-wrap ink-legal-layout" {
                nav class="ink-legal-nav" aria-label="Legal documents" {
                    @for item in LEGAL_DOCS {
                        a href=(item.path) aria-current=[if item.slug == doc.slug { Some("page") } else { None }] {
                            (item.label)
                        }
                    }
                }
                article class="ink-prose" {
                    (render_markdown(&cleaned_md))

                    @if let Some(report) = bom {
                        h2 id="component-inventory" { "Live Release Component Inventory (" (report.components.len()) " packages)" }
                        div class="ink-table-wrap" {
                            table class="ink-table" {
                                thead {
                                    tr {
                                        th { "Component" }
                                        th { "Version" }
                                        th { "License (SPDX)" }
                                        th { "Package URL" }
                                    }
                                }
                                tbody {
                                    @for comp in &report.components {
                                        tr {
                                            td style="font-weight:600;" { (comp.name) }
                                            td { code { (comp.version) } }
                                            td { code { (comp.license) } }
                                            td { code { (comp.purl) } }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Renders `/404.html`.
#[must_use]
pub fn not_found_page() -> Markup {
    html! {
        section class="ink-section" {
            div class="ink-wrap ink-narrow" {
                span class="ink-eyebrow" { "404" }
                h1 class="ink-h1" { "Page not " em { "found." } }
                p class="ink-lead" { "That link doesn’t point anywhere on getinkling.dev." }
                div class="ink-cta-row" {
                    a class="ink-btn ink-btn-primary" href="/" { "Back to home" (icons::arrow_right()) }
                    a class="ink-btn ink-btn-secondary" href="/download" { (icons::download()) "Download Inkling" }
                }
            }
        }
    }
}
