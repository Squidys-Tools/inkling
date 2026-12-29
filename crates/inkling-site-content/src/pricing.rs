//! Pricing tiers and feature comparison table for `/pricing` (cloud-gated).

/// One pricing plan card.
#[derive(Debug, Clone, Copy)]
pub struct PricingTier {
    pub eyebrow: &'static str,
    pub badge: Option<&'static str>,
    pub name: &'static str,
    pub summary: &'static str,
    pub price: &'static str,
    pub cadence: &'static str,
    pub cta_label: &'static str,
    pub cta_href: Option<&'static str>,
    pub highlighted: bool,
    pub features: &'static [&'static str],
}

/// One row in the plan comparison table.
#[derive(Debug, Clone, Copy)]
pub struct ComparisonRow {
    pub feature: &'static str,
    pub local: &'static str,
    pub cloud: &'static str,
    pub team: &'static str,
}

/// Pricing tiers shown on `/pricing`.
pub const PRICING_TIERS: &[PricingTier] = &[
    PricingTier {
        eyebrow: "Open source",
        badge: None,
        name: "Local",
        summary: "The full native desktop app, running completely offline on your own computer.",
        price: "$0",
        cadence: "forever · MIT",
        cta_label: "Download free",
        cta_href: Some("/download"),
        highlighted: false,
        features: &[
            "Windows, macOS & Linux native GPU desktop apps",
            "Unlimited local items, notes, books, PDFs & files",
            "Offline full-text + semantic search, OCR, Piles & Trails",
            "Chrome extension & local MCP server",
            "Zero accounts, zero telemetry",
        ],
    },
    PricingTier {
        eyebrow: "Invite-only beta",
        badge: Some("Beta Founder lock-in: $29/yr"),
        name: "Inkling Cloud",
        summary: "Encrypted sync across every device, web access, and private shared links.",
        price: "$39",
        cadence: "/ year",
        cta_label: "Explore Inkling Cloud",
        cta_href: Some("/cloud"),
        highlighted: true,
        features: &[
            "Everything in Local, synced automatically",
            "15 GB encrypted cloud storage",
            "Web app at app.getinkling.dev",
            "Managed or Zero-Knowledge E2EE + 24-word recovery",
            "Fragment-encrypted shared Pile & Trail links",
            "Americas region live (EU & Asia as demand grows)",
        ],
    },
    PricingTier {
        eyebrow: "Coming soon",
        badge: None,
        name: "Inkling Team",
        summary: "Shared knowledge libraries and encrypted Piles for small studios and teams.",
        price: "Coming soon",
        cadence: "",
        cta_label: "Not yet available",
        cta_href: None,
        highlighted: false,
        features: &[
            "Shared team Piles, Trails & permissions",
            "Centralized team billing & quotas",
            "SSO / SAML & admin controls",
            "Priority regional deployments",
        ],
    },
];

/// Feature comparison rows rendered beneath the pricing cards.
pub const COMPARISON_ROWS: &[ComparisonRow] = &[
    ComparisonRow {
        feature: "Desktop app (macOS, Windows, Linux)",
        local: "Included",
        cloud: "Included",
        team: "Included",
    },
    ComparisonRow {
        feature: "Local SQLite library & offline search",
        local: "Unlimited",
        cloud: "Unlimited",
        team: "Unlimited",
    },
    ComparisonRow {
        feature: "Offline semantic search, OCR, Piles & Trails",
        local: "Included",
        cloud: "Included",
        team: "Included",
    },
    ComparisonRow {
        feature: "Browser extension & local MCP server",
        local: "Included",
        cloud: "Included",
        team: "Included",
    },
    ComparisonRow {
        feature: "Encrypted cross-device sync",
        local: "—",
        cloud: "15 GB",
        team: "Shared quotas",
    },
    ComparisonRow {
        feature: "Web app (app.getinkling.dev)",
        local: "—",
        cloud: "Included",
        team: "Included",
    },
    ComparisonRow {
        feature: "Fragment-encrypted shared links",
        local: "—",
        cloud: "Included",
        team: "Included",
    },
    ComparisonRow {
        feature: "Zero-Knowledge E2EE mode",
        local: "Local only",
        cloud: "Optional",
        team: "Optional",
    },
];
