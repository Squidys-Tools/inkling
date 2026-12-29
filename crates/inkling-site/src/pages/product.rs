//! Product pages: `/features`, `/download`, `/changelog`, and `/changelog/<version>`.

use inkling_site_content::REPOSITORY_URL;
use inkling_site_content::changelog::{STABLE_RELEASES, StableRelease};
use inkling_site_content::marketing::FEATURES;
use inkling_web_ui::components::{eyebrow, info_card, page_top};
use inkling_web_ui::{Markup, html, icons};

/// Renders `/features`.
#[must_use]
pub fn features_page() -> Markup {
    html! {
        (page_top(
            "Capabilities",
            "Built for",
            "quiet focus.",
            "Every feature runs locally against your SQLite library — fast keyboard flows, crisp reading, and zero lock-in.",
        ))

        section class="ink-section ink-section-paper" {
            div class="ink-wrap" {
                div class="ink-grid-3" {
                    @for feat in FEATURES {
                        (info_card(feat.tag, feat.title, feat.body))
                    }
                }
            }
        }

        section class="ink-section" {
            div class="ink-wrap ink-grid-2" {
                div class="ink-card" style="padding:14px;" {
                    img src="/media/app/reader.webp" alt="Inkling editorial Markdown reader" style="border-radius:10px;";
                    h3 style="margin-top:8px;" { "Editorial Reader & Margin Notes" }
                    p { "Read cleaned web essays at your preferred measure and attach personal margin notes that stay searchable forever." }
                }
                div class="ink-card" style="padding:14px;" {
                    img src="/media/app/searchkyoto.webp" alt="Instant offline search across text and OCR" style="border-radius:10px;";
                    h3 style="margin-top:8px;" { "Instant Offline Recall" }
                    p { "Filter by item kind, jump straight to a Pile or Trail, or press Cmd+Shift+P for the command palette." }
                }
            }
        }
    }
}

/// Renders `/download` with clean channel tabs (Stable / Beta) and Homebrew instructions.
#[must_use]
pub fn download_page(version: &str) -> Markup {
    let releases_url = format!("{REPOSITORY_URL}/releases");
    html! {
        (page_top(
            "Desktop App",
            "Download",
            "inkling.",
            "Native GPU builds for macOS, Windows, and Linux. Free forever under the MIT license.",
        ))

        section class="ink-section ink-section-paper" data-channel-tabs="1" {
            div class="ink-wrap" {
                div style="display:flex;justify-content:space-between;align-items:center;gap:16px;flex-wrap:wrap;margin-bottom:28px;" {
                    div {
                        (eyebrow("Release channel"))
                        h2 class="ink-h2" style="margin:6px 0 0;font-size:28px;" { "Choose your build" }
                    }
                    div class="ink-tabs" role="tablist" aria-label="Release channel" {
                        button class="ink-tab-btn" type="button" role="tab" aria-selected="true" data-channel-tab="stable" { "Stable" }
                        button class="ink-tab-btn" type="button" role="tab" aria-selected="false" data-channel-tab="beta" { "Beta (Nightly)" }
                    }
                }

                div data-channel-panel="stable" {
                    div class="ink-grid-3" {
                        article class="ink-card" {
                            span class="ink-eyebrow" { "macOS · Apple Silicon & Intel" }
                            h3 { "macOS" }
                            p { "Install via Homebrew Cask or download the native .dmg bundle from GitHub Releases." }
                            pre class="ink-code-block" { "brew install --cask getinkling/tap/inkling" }
                            a class="ink-btn ink-btn-primary" href=(format!("{releases_url}/latest")) rel="noreferrer" {
                                (icons::download()) "Download v" (version)
                            }
                        }
                        article class="ink-card" {
                            span class="ink-eyebrow" { "Windows · x64" }
                            h3 { "Windows" }
                            p { "Native Rust GPU executable and installer package from GitHub Releases." }
                            a class="ink-btn ink-btn-secondary" href=(format!("{releases_url}/latest")) rel="noreferrer" style="margin-top:auto;" {
                                (icons::download()) "Download for Windows"
                            }
                        }
                        article class="ink-card" {
                            span class="ink-eyebrow" { "Linux · x86_64 & ARM64" }
                            h3 { "Linux" }
                            p { "Native Wayland & X11 build distributed via AppImage and tarball." }
                            a class="ink-btn ink-btn-secondary" href=(format!("{releases_url}/latest")) rel="noreferrer" style="margin-top:auto;" {
                                (icons::download()) "Download for Linux"
                            }
                        }
                    }
                }

                div data-channel-panel="beta" hidden {
                    div class="ink-card ink-card-sunken" {
                        span class="ink-eyebrow" { "Beta channel" }
                        h3 { "Nightly prereleases" }
                        p { "Track the latest work from main via the beta Homebrew cask or GitHub prereleases." }
                        pre class="ink-code-block" { "brew install --cask getinkling/tap/inkling-beta" }
                        div class="ink-cta-row" {
                            a class="ink-btn ink-btn-secondary" href=(releases_url) rel="noreferrer" {
                                "Browse all releases on GitHub" (icons::external())
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Renders `/changelog` listing stable releases only.
#[must_use]
pub fn changelog_index_page() -> Markup {
    html! {
        (page_top(
            "Release Notes",
            "What’s",
            "new.",
            "Stable releases for Inkling.",
        ))

        section class="ink-section ink-section-paper" {
            div class="ink-wrap" {
                @for rel in STABLE_RELEASES {
                    article class="ink-release-row" {
                        h2 class="ink-release-ver" {
                            a href=(format!("/changelog/{}", rel.version)) {
                                span class="v" { "v" }
                                (rel.version)
                            }
                        }
                        div style="display:grid;gap:14px;" {
                            @for item in rel.items {
                                div style="display:flex;align-items:baseline;gap:14px;flex-wrap:wrap;" {
                                    span class="ink-pill ink-pill-new" { (item.kind.label()) }
                                    a href=(format!("/changelog/{}", rel.version)) style="font-size:19px;font-weight:600;text-decoration:none;" {
                                        (item.text)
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

/// Renders `/changelog/<version>` for a single stable release.
#[must_use]
pub fn changelog_version_page(release: &StableRelease) -> Markup {
    html! {
        (page_top(
            "Stable Release",
            "Inkling",
            &format!("v{}", release.version),
            release.summary,
        ))

        section class="ink-section ink-section-paper" {
            div class="ink-wrap ink-narrow" {
                div style="display:grid;gap:16px;" {
                    @for item in release.items {
                        div class="ink-card" {
                            span class="ink-pill ink-pill-new" { (item.kind.label()) }
                            p style="font-size:17px;color:var(--ink-text-strong);font-weight:500;" { (item.text) }
                        }
                    }
                }
                div class="ink-cta-row" style="margin-top:28px;" {
                    a class="ink-btn ink-btn-secondary" href="/changelog" { "All releases" }
                    a class="ink-btn ink-btn-primary" href="/download" { (icons::download()) "Download v" (release.version) }
                }
            }
        }
    }
}
