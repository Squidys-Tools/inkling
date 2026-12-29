//! Editorial landing page (`/`) for `getinkling.dev`.

use inkling_site_content::REPOSITORY_URL;
use inkling_site_content::marketing::{FAQ, FEATURES};
use inkling_web_ui::components::{eyebrow, info_card};
use inkling_web_ui::{Markup, html, icons};

/// Renders the main landing page (`/`).
#[must_use]
pub fn home_page() -> Markup {
    html! {
        section class="ink-hero" {
            div class="ink-wrap ink-hero-grid" {
                div {
                    span class="ink-eyebrow" { "Local-first · Open source · Native Rust" }
                    h1 class="ink-h1" {
                        "Save it now. " br;
                        em { "Find it later." }
                    }
                    p class="ink-lead" {
                        "Inkling is a calm personal library for articles, notes, quotes, PDFs, books, and screenshots — stored locally in SQLite and rendered natively in Rust."
                    }
                    div class="ink-cta-row" {
                        a class="ink-btn ink-btn-primary" href="/download" {
                            (icons::download()) "Download Inkling"
                        }
                        a class="ink-btn ink-btn-ghost" href="/features" {
                            "Explore features" (icons::arrow_right())
                        }
                        a class="ink-btn ink-btn-ghost" href="/cloud" data-cloud-only="1" {
                            "Inkling Cloud" (icons::arrow_right())
                        }
                    }
                }
                div class="ink-hero-card" {
                    img src="/media/app/library.webp" alt="Inkling native library grid showing articles, notes, quotes, books, and Piles";
                }
            }
        }

        section class="ink-section ink-section-paper" {
            div class="ink-wrap" {
                (eyebrow("Why Inkling"))
                h2 class="ink-h2" { "A studio table, " em { "not a spreadsheet." } }
                div class="ink-grid-3" style="margin-top:28px;" {
                    @for feat in FEATURES {
                        (info_card(feat.tag, feat.title, feat.body))
                    }
                }
            }
        }

        section class="ink-section" {
            div class="ink-wrap ink-grid-2" style="align-items:center;gap:40px;" {
                div {
                    (eyebrow("Piles & Trails"))
                    h2 class="ink-h2" { "Gather by hand, or " em { "follow a Trail." } }
                    p {
                        "Group anything you’re collecting into color-coded Piles, or save a live search as a Trail that updates itself whenever a matching note, quote, or article arrives."
                    }
                    div class="ink-cta-row" style="margin-top:20px;" {
                        a class="ink-btn ink-btn-secondary" href="/features" {
                            "See how Piles & Trails work" (icons::arrow_right())
                        }
                    }
                }
                div class="ink-card" style="padding:12px;" {
                    img src="/media/app/kyotospace.webp" alt="A curated Pile in Inkling" style="border-radius:10px;";
                }
            }
        }

        section class="ink-section ink-section-paper" {
            div class="ink-wrap ink-narrow" {
                (eyebrow("Questions"))
                h2 class="ink-h2" { "Common " em { "questions." } }
                div class="ink-faq" style="margin-top:24px;" {
                    @for item in FAQ {
                        details {
                            summary { (item.question) }
                            p { (item.answer) }
                        }
                    }
                }
            }
        }

        section class="ink-section ink-section-dark" {
            div class="ink-wrap" style="display:flex;justify-content:space-between;align-items:center;gap:24px;flex-wrap:wrap;" {
                div {
                    span class="ink-eyebrow" style="color:rgba(246,241,232,0.6);" { "Free & MIT-licensed" }
                    h2 class="ink-h2" style="margin-bottom:0;" { "Your library belongs on " em { "your desk." } }
                }
                div class="ink-cta-row" {
                    a class="ink-btn ink-btn-accent" href="/download" {
                        (icons::download()) "Download for Desktop"
                    }
                    a class="ink-btn ink-btn-ghost" href=(REPOSITORY_URL) rel="noreferrer" style="color:#f6f1e8;border-color:rgba(246,241,232,0.3);" {
                        "View source" (icons::external())
                    }
                }
            }
        }
    }
}
