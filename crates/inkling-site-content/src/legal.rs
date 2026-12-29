//! Embedded legal documents rendered at `/legal/<slug>`.

/// Metadata and raw Markdown source for one legal document.
#[derive(Debug, Clone, Copy)]
pub struct LegalDoc {
    pub slug: &'static str,
    pub path: &'static str,
    pub label: &'static str,
    pub title: &'static str,
    pub accent: &'static str,
    pub summary: &'static str,
    pub markdown: &'static str,
}

/// All nine Inkling legal documents in navigation order.
pub const LEGAL_DOCS: &[LegalDoc] = &[
    LegalDoc {
        slug: "privacy",
        path: "/legal/privacy",
        label: "Privacy Policy",
        title: "Privacy",
        accent: "policy.",
        summary: "What we collect through Inkling Cloud and this site, what we never collect from the app, and your rights.",
        markdown: include_str!("../content/legal/privacy.md"),
    },
    LegalDoc {
        slug: "terms",
        path: "/legal/terms",
        label: "Terms of Service",
        title: "Terms of",
        accent: "service.",
        summary: "The agreement for Inkling Cloud: the beta, encryption and your keys, shared links, fees, and leaving.",
        markdown: include_str!("../content/legal/terms.md"),
    },
    LegalDoc {
        slug: "acceptable-use",
        path: "/legal/acceptable-use",
        label: "Acceptable Use",
        title: "Acceptable",
        accent: "use.",
        summary: "What is not allowed on Inkling Cloud or shared Pile and Trail links, and how abuse reports are handled.",
        markdown: include_str!("../content/legal/acceptable-use.md"),
    },
    LegalDoc {
        slug: "copyright",
        path: "/legal/copyright",
        label: "Copyright & Takedown",
        title: "Copyright &",
        accent: "takedowns.",
        summary: "How to submit copyright takedown notices, counter-notices, and repeat-infringer rules.",
        markdown: include_str!("../content/legal/copyright.md"),
    },
    LegalDoc {
        slug: "refunds",
        path: "/legal/refunds",
        label: "Billing & Refunds",
        title: "Billing &",
        accent: "refunds.",
        summary: "Invite-only beta terms, Beta Founder lock-in rules, cancellations, and 14-day initial refunds.",
        markdown: include_str!("../content/legal/refunds.md"),
    },
    LegalDoc {
        slug: "cookies",
        path: "/legal/cookies",
        label: "Cookie Notice",
        title: "Cookie",
        accent: "notice.",
        summary: "Strictly necessary session storage only — no ad trackers, no cross-site cookies.",
        markdown: include_str!("../content/legal/cookies.md"),
    },
    LegalDoc {
        slug: "subprocessors",
        path: "/legal/subprocessors",
        label: "Subprocessors",
        title: "Subprocessors",
        accent: "list.",
        summary: "Infrastructure providers supporting Inkling Cloud and how notice of changes works.",
        markdown: include_str!("../content/legal/subprocessors.md"),
    },
    LegalDoc {
        slug: "open-source",
        path: "/legal/open-source",
        label: "Open Source & Licenses",
        title: "Open source",
        accent: "licenses.",
        summary: "Inkling’s MIT license and the full SPDX inventory of third-party components shipped in releases.",
        markdown: include_str!("../content/legal/open-source.md"),
    },
    LegalDoc {
        slug: "trademarks",
        path: "/legal/trademarks",
        label: "Trademarks",
        title: "Trademark",
        accent: "guidelines.",
        summary: "How to reference the Inkling name and Blot mark accurately.",
        markdown: include_str!("../content/legal/trademarks.md"),
    },
];

/// Finds a legal document by URL slug.
#[must_use]
pub fn find_legal_doc(slug: &str) -> Option<&'static LegalDoc> {
    LEGAL_DOCS.iter().find(|doc| doc.slug == slug)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_nine_legal_docs_are_embedded_and_non_empty() {
        assert_eq!(LEGAL_DOCS.len(), 9);
        for doc in LEGAL_DOCS {
            assert!(!doc.markdown.trim().is_empty(), "empty {}", doc.slug);
            assert!(find_legal_doc(doc.slug).is_some());
        }
    }
}
