//! Landing page features, FAQ, and product pillars (strictly Piles & Trails vocabulary).

/// One feature card shown on `/` and `/features`.
#[derive(Debug, Clone, Copy)]
pub struct FeatureItem {
    pub tag: &'static str,
    pub title: &'static str,
    pub body: &'static str,
}

/// One FAQ entry shown on `/`.
#[derive(Debug, Clone, Copy)]
pub struct FaqItem {
    pub question: &'static str,
    pub answer: &'static str,
}

/// Core pillars highlighted on the landing page and `/features`.
pub const FEATURES: &[FeatureItem] = &[
    FeatureItem {
        tag: "Capture",
        title: "Keep anything in one stroke",
        body: "Drop in web articles, passages, quick notes, PDFs, EPUB books, screenshots, or bookmarks. Everything lands in a single local SQLite file you own forever.",
    },
    FeatureItem {
        tag: "Piles & Trails",
        title: "Organize loosely, rediscover fast",
        body: "Gather hand-picked items into color-coded Piles, or define Trails that live-filter your library by keyword and item type without filing a single folder.",
    },
    FeatureItem {
        tag: "Find",
        title: "Search by memory, OCR, or color",
        body: "SQLite FTS5, offline semantic embeddings, and local screenshot OCR find the exact line, margin note, or illustration you half-remembered — with zero cloud round-trips.",
    },
    FeatureItem {
        tag: "Reader & Writer",
        title: "A quiet studio table for reading",
        body: "Strip clutter from saved web essays into an adjustable-measure editorial reader, sketch margin notes beside any item, or write distraction-free Markdown notes.",
    },
    FeatureItem {
        tag: "Native Rust GPU",
        title: "Instant keystrokes, zero WebView bloat",
        body: "Built natively in Rust with GPU-accelerated rendering, real OS menus, keyboard-first navigation, and a tiny binary footprint across macOS, Windows, and Linux.",
    },
    FeatureItem {
        tag: "Local MCP & Extension",
        title: "Connect your tools on your terms",
        body: "Save pages in one click with the Chrome extension, or grant local AI assistants granular read and save access through Inkling’s loopback MCP server.",
    },
];

/// Frequently asked questions shown on `/`.
pub const FAQ: &[FaqItem] = &[
    FaqItem {
        question: "Where does my library live?",
        answer: "Everything you save lives on your own computer inside a standard SQLite database and plain local asset folder. You can back it up, export it, or inspect it anytime.",
    },
    FaqItem {
        question: "Does Inkling require an account or send telemetry?",
        answer: "No. The desktop app works 100% offline with zero accounts, zero analytics, and zero background tracking.",
    },
    FaqItem {
        question: "What is the difference between a Pile and a Trail?",
        answer: "A Pile is a collection of items you group together by hand. A Trail is a live saved search that automatically gathers items matching a keyword or type.",
    },
    FaqItem {
        question: "Can I import my existing bookmarks?",
        answer: "Yes. Paste plain URLs, Markdown links, Netscape HTML browser exports, or Pocket, Raindrop, and Readwise CSV files straight into Quick Capture.",
    },
    FaqItem {
        question: "Is Inkling open source?",
        answer: "Yes. Inkling’s desktop client, local backend, browser extension, and website are MIT-licensed on GitHub.",
    },
];
