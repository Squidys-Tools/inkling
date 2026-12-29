//! Cloud-gated pages (`/cloud`, `/pricing`, `/security`) unlocked via `inklingTemp.enableCloudPages()`.

use inkling_site_content::pricing::{COMPARISON_ROWS, PRICING_TIERS};
use inkling_web_ui::components::{check_item, eyebrow, info_card, page_top};
use inkling_web_ui::{Markup, html, icons};

/// Renders `/cloud`.
#[must_use]
pub fn cloud_page() -> Markup {
    html! {
        (page_top(
            "Optional Sync · Invite-only Beta",
            "Inkling",
            "Cloud.",
            "Encrypted cross-device sync, web access at app.getinkling.dev, and fragment-encrypted shared Pile and Trail links — without giving up local ownership.",
        ))

        section class="ink-section ink-section-paper" {
            div class="ink-wrap ink-grid-3" {
                (info_card(
                    "Sync",
                    "Local-first, synced everywhere",
                    "Your desktop SQLite library stays the source of truth. Inkling Cloud synchronizes deltas and encrypted assets seamlessly across devices.",
                ))
                (info_card(
                    "Encryption",
                    "Managed or Zero-Knowledge E2EE",
                    "Choose standard encryption in transit and at rest, or enable Zero-Knowledge E2EE backed by a 24-word recovery phrase that never leaves your device.",
                ))
                (info_card(
                    "Sharing",
                    "Fragment-encrypted share links",
                    "Share any Pile or Trail at app.getinkling.dev/s/<slug>#<key> where the decryption key lives exclusively in the URL fragment.",
                ))
            }
        }

        section class="ink-section" {
            div class="ink-wrap ink-narrow" {
                (eyebrow("Regions"))
                h2 class="ink-h2" { "Americas live, " em { "expanding with demand." } }
                p {
                    "Inkling Cloud currently serves from our Americas region. EU and Asia regions are planned and will roll out as demand grows."
                }
                div class="ink-cta-row" style="margin-top:20px;" {
                    a class="ink-btn ink-btn-primary" href="/pricing" { "View pricing" (icons::arrow_right()) }
                    a class="ink-btn ink-btn-secondary" href="/security" { (icons::shield()) "Read security model" }
                }
            }
        }
    }
}

/// Renders `/pricing`.
#[must_use]
pub fn pricing_page() -> Markup {
    html! {
        (page_top(
            "Plans",
            "Pricing &",
            "plans.",
            "Inkling’s desktop app is free and MIT-licensed forever. Inkling Cloud funds ongoing development with optional encrypted sync.",
        ))

        section class="ink-section ink-section-paper" {
            div class="ink-wrap" {
                div class="ink-grid-3" {
                    @for tier in PRICING_TIERS {
                        article class=(if tier.highlighted { "ink-card ink-card-dark" } else { "ink-card" }) {
                            span class="ink-eyebrow" { (tier.eyebrow) }
                            @if let Some(badge) = tier.badge {
                                span class="ink-pill ink-pill-copper" { (badge) }
                            }
                            h3 style="font-size:24px;" { (tier.name) }
                            p { (tier.summary) }
                            div class="ink-price" {
                                (tier.price)
                                @if !tier.cadence.is_empty() {
                                    " " span { (tier.cadence) }
                                }
                            }
                            @if let Some(href) = tier.cta_href {
                                a class=(if tier.highlighted { "ink-btn ink-btn-accent" } else { "ink-btn ink-btn-primary" }) href=(href) {
                                    (tier.cta_label) (icons::arrow_right())
                                }
                            } @else {
                                span class="ink-btn ink-btn-ghost" aria-disabled="true" { (tier.cta_label) }
                            }
                            ul class="ink-check-list" {
                                @for feat in tier.features {
                                    (check_item(feat))
                                }
                            }
                        }
                    }
                }

                div style="margin-top:56px;" {
                    h2 class="ink-h2" { "Compare " em { "plans." } }
                    div class="ink-table-wrap" {
                        table class="ink-table" {
                            thead {
                                tr {
                                    th { "Feature" }
                                    th { "Local" }
                                    th { "Inkling Cloud" }
                                    th { "Inkling Team" }
                                }
                            }
                            tbody {
                                @for row in COMPARISON_ROWS {
                                    tr {
                                        td style="font-weight:600;" { (row.feature) }
                                        td { (row.local) }
                                        td style="font-weight:600;" { (row.cloud) }
                                        td { (row.team) }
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

/// Renders `/security`.
#[must_use]
pub fn security_page() -> Markup {
    html! {
        (page_top(
            "Security Posture",
            "Security &",
            "privacy.",
            "How Inkling protects your library locally on disk, over the wire, and in optional Zero-Knowledge Inkling Cloud.",
        ))

        section class="ink-section ink-section-paper" {
            div class="ink-wrap ink-grid-2" {
                (info_card(
                    "Local Desktop",
                    "Zero telemetry, sanitized HTML",
                    "The desktop app never phones home. Fetched article HTML is sanitized with ammonia in Rust before storage, and the local MCP endpoint binds strictly to 127.0.0.1.",
                ))
                (info_card(
                    "Zero-Knowledge E2EE",
                    "Client-side AEAD & 24-word recovery",
                    "When Zero-Knowledge mode is enabled on Inkling Cloud, items and blobs are encrypted client-side before upload. Servers store only ciphertext.",
                ))
                (info_card(
                    "Shared Links",
                    "Keys stay in the URL fragment",
                    "Private shared Pile and Trail links place the symmetric key after the # fragment so it is never transmitted in HTTP requests or server access logs.",
                ))
                (info_card(
                    "Reporting",
                    "Vulnerability disclosure",
                    "Found a security issue? Report it privately via GitHub Security Advisories on getinkling/inkling or contact security@getinkling.dev once active.",
                ))
            }
        }
    }
}
