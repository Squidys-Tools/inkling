//! Complete editorial stylesheet for Inkling's web surfaces combining `inkling-rune-kit`
//! generated CSS tokens with responsive layout, typography, cards, tables, and Cloud-gate rules.

use crate::tokens::render_tokens_css;

/// Returns the full stylesheet (tokens + layout + components) ready for emission to `/assets/`.
#[must_use]
pub fn build_stylesheet() -> String {
    let mut css = render_tokens_css();
    css.push_str(BASE_CSS);
    css
}

const BASE_CSS: &str = r#"
@font-face {
  font-family: 'Epilogue';
  src: url('/media/epilogue-latin.woff2') format('woff2');
  font-weight: 100 900;
  font-display: swap;
}

*, *::before, *::after { box-sizing: border-box; }
html { scroll-behavior: smooth; }
body {
  margin: 0;
  background: var(--ink-app);
  color: var(--ink-text);
  font-family: var(--ink-font-sans);
  font-size: 16px;
  line-height: 1.6;
  -webkit-font-smoothing: antialiased;
}
a { color: inherit; }
img { max-width: 100%; height: auto; display: block; }
code, pre { font-family: var(--ink-font-mono); }

.ink-icon { display: inline-block; vertical-align: -2px; flex-shrink: 0; }
.ink-blot-mark { display: inline-block; flex-shrink: 0; }
.ink-wrap { width: 100%; max-width: var(--ink-max-w); margin: 0 auto; padding: 0 24px; }
.ink-narrow { max-width: 780px; margin: 0 auto; }

/* Cloud & legal route gating (unlocked via inklingTemp.enableCloudPages() in console) */
html:not([data-cloud-pages="1"]) [data-cloud-only="1"] { display: none !important; }
html:not([data-cloud-pages="1"]) [data-gated-page="1"] .ink-gated-content { display: none; }
html[data-cloud-pages="1"] [data-gated-page="1"] .ink-gated-fallback { display: none; }

/* Header */
.ink-header {
  position: sticky; top: 0; z-index: 40;
  background: color-mix(in srgb, var(--ink-app) 88%, transparent);
  backdrop-filter: blur(12px);
  border-bottom: 1px solid var(--ink-border);
}
.ink-header-inner {
  display: flex; align-items: center; justify-content: space-between; gap: 20px;
  min-height: 64px;
}
.ink-brand {
  display: inline-flex; align-items: center; gap: 10px;
  text-decoration: none; font-weight: 700; font-size: 18px; letter-spacing: -0.025em;
  color: var(--ink-text-strong);
}
.ink-nav { display: flex; align-items: center; gap: 22px; flex-wrap: wrap; }
.ink-nav a {
  text-decoration: none; font-size: 14px; font-weight: 500; color: var(--ink-text-soft);
  transition: color 0.15s ease;
}
.ink-nav a:hover, .ink-nav a[aria-current="page"] { color: var(--ink-text-strong); }
.ink-header-actions { display: flex; align-items: center; gap: 10px; }

/* Buttons */
.ink-btn {
  display: inline-flex; align-items: center; justify-content: center; gap: 8px;
  min-height: 40px; padding: 0 18px; border-radius: 10px;
  font-size: 14px; font-weight: 600; text-decoration: none; cursor: pointer;
  border: 1px solid transparent; transition: transform 0.12s ease, background 0.15s ease, border-color 0.15s ease;
}
.ink-btn:active { transform: translateY(1px); }
.ink-btn-primary { background: var(--ink-text-strong); color: var(--ink-surface); }
.ink-btn-primary:hover { background: var(--ink-cobalt); color: #ffffff; }
.ink-btn-accent { background: var(--ink-accent); color: var(--ink-on-accent); }
.ink-btn-accent:hover { background: var(--ink-accent-strong); }
.ink-btn-secondary { background: var(--ink-surface); color: var(--ink-text-strong); border-color: var(--ink-border-strong); }
.ink-btn-secondary:hover { background: var(--ink-hover); }
.ink-btn-ghost { background: transparent; color: var(--ink-text-soft); border-color: var(--ink-border); }
.ink-btn-ghost:hover { color: var(--ink-text-strong); border-color: var(--ink-border-strong); }

/* Hero & Page Tops */
.ink-hero {
  background: var(--ink-cobalt); color: #f6f1e8;
  padding: 76px 0 84px;
  border-bottom: 1px solid rgba(255, 255, 255, 0.14);
}
.ink-hero-grid {
  display: grid; grid-template-columns: minmax(0, 1.15fr) minmax(0, 0.85fr);
  gap: 48px; align-items: center;
}
.ink-eyebrow {
  display: inline-flex; align-items: center; gap: 8px;
  font-family: var(--ink-font-mono); font-size: 11px; font-weight: 600;
  letter-spacing: 0.1em; text-transform: uppercase; color: var(--ink-muted);
}
.ink-hero .ink-eyebrow { color: rgba(246, 241, 232, 0.8); }
.ink-h1 {
  margin: 14px 0 18px;
  font-size: clamp(40px, 6vw, 68px); line-height: 0.98; letter-spacing: -0.04em; font-weight: 800;
}
.ink-h1 em { font-family: var(--ink-font-serif); font-style: italic; font-weight: 500; color: var(--ink-peach); }
.ink-page-top {
  background: #0f0e0d; color: #f6f1e8; padding: 64px 0 56px;
}
.ink-page-top .ink-h1 em { color: var(--ink-lavender); }
.ink-lead { margin: 0 0 26px; font-size: clamp(17px, 2vw, 20px); line-height: 1.5; max-width: 60ch; opacity: 0.9; }
.ink-cta-row { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
.ink-hero .ink-btn-primary { background: #f6f1e8; color: #0f0e0d; }
.ink-hero .ink-btn-primary:hover { background: #ffffff; color: #0f0e0d; }
.ink-hero .ink-btn-ghost { color: #f6f1e8; border-color: rgba(246, 241, 232, 0.35); }
.ink-hero .ink-btn-ghost:hover { border-color: #f6f1e8; background: rgba(255,255,255,0.08); }

.ink-hero-card {
  background: rgba(15, 14, 13, 0.35);
  border: 1px solid rgba(255, 255, 255, 0.18);
  border-radius: var(--ink-radius-lg); padding: 16px;
  box-shadow: 0 24px 60px rgba(0, 0, 0, 0.3);
}
.ink-hero-card img { border-radius: 12px; width: 100%; }

/* Sections & Grids */
.ink-section { padding: 72px 0; border-bottom: 1px solid var(--ink-border); }
.ink-section-paper { background: var(--ink-surface); }
.ink-section-dark { background: #0f0e0d; color: #f6f1e8; }
.ink-h2 {
  margin: 10px 0 14px; font-size: clamp(28px, 3.6vw, 42px);
  line-height: 1.08; letter-spacing: -0.03em; font-weight: 800; color: var(--ink-text-strong);
}
.ink-h2 em { font-family: var(--ink-font-serif); font-style: italic; font-weight: 500; }
.ink-section-dark .ink-h2 { color: #f6f1e8; }
.ink-grid-2 { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 20px; }
.ink-grid-3 { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 20px; }

/* Cards */
.ink-card {
  background: var(--ink-surface); border: 1px solid var(--ink-border);
  border-radius: var(--ink-radius-md); padding: 24px;
  display: flex; flex-direction: column; gap: 10px;
}
.ink-card-sunken { background: var(--ink-sunken); }
.ink-card-dark { background: #141311; color: #f6f1e8; border-color: #2f2c28; }
.ink-card h3 { margin: 0; font-size: 18px; letter-spacing: -0.02em; color: var(--ink-text-strong); }
.ink-card-dark h3 { color: #f6f1e8; }
.ink-card p { margin: 0; font-size: 14.5px; color: var(--ink-text-soft); }
.ink-card-dark p { color: rgba(246, 241, 232, 0.78); }
.ink-pill {
  display: inline-flex; align-items: center; gap: 6px; padding: 4px 10px;
  border-radius: 999px; font-family: var(--ink-font-mono); font-size: 11px; font-weight: 600;
  text-transform: uppercase; letter-spacing: 0.08em; width: fit-content;
}
.ink-pill-new { background: var(--ink-lavender); color: #191822; }
.ink-pill-copper { background: var(--ink-accent-soft); color: var(--ink-accent-strong); border: 1px solid var(--ink-accent); }

/* Pricing */
.ink-price { font-size: 40px; font-weight: 800; letter-spacing: -0.04em; line-height: 1; margin: 8px 0; }
.ink-price span { font-size: 14px; font-weight: 500; opacity: 0.72; }
.ink-check-list { list-style: none; padding: 0; margin: 12px 0 0; display: grid; gap: 8px; font-size: 14px; }
.ink-check-list li { display: flex; align-items: flex-start; gap: 8px; }
.ink-check-list .ink-icon { color: var(--ink-accent); margin-top: 3px; }

/* Tables */
.ink-table-wrap {
  width: 100%; overflow-x: auto; -webkit-overflow-scrolling: touch;
  border: 1px solid var(--ink-border); border-radius: var(--ink-radius-md);
  background: var(--ink-surface); margin: 20px 0;
}
.ink-table-wrap table, table.ink-table { width: 100%; border-collapse: collapse; font-size: 14px; }
.ink-table-wrap th, .ink-table-wrap td, table.ink-table th, table.ink-table td {
  text-align: left; padding: 12px 16px; border-bottom: 1px solid var(--ink-border); vertical-align: top;
}
.ink-table-wrap th, table.ink-table th {
  font-family: var(--ink-font-mono); font-size: 11px; letter-spacing: 0.08em;
  text-transform: uppercase; color: var(--ink-muted); background: var(--ink-sunken);
}
.ink-table-wrap tr:last-child td, table.ink-table tr:last-child td { border-bottom: 0; }

/* Changelog */
.ink-release-row {
  display: grid; grid-template-columns: minmax(170px, 240px) minmax(0, 1fr);
  gap: 32px; padding: 36px 0; border-top: 1px solid var(--ink-border); align-items: start;
}
.ink-release-ver {
  margin: 0; font-size: clamp(42px, 5vw, 64px); line-height: 0.95;
  letter-spacing: -0.05em; font-weight: 800;
}
.ink-release-ver a { text-decoration: none; }
.ink-release-ver a:hover { color: var(--ink-cobalt); }
.ink-release-ver .v { font-family: var(--ink-font-serif); font-style: italic; font-weight: 500; font-size: 0.55em; color: var(--ink-accent); margin-right: 2px; }

/* Download channel tabs & code snippet */
.ink-tabs {
  display: inline-flex; gap: 4px; padding: 4px; border-radius: 10px;
  background: var(--ink-sunken); border: 1px solid var(--ink-border);
}
.ink-tab-btn {
  border: 0; background: transparent; color: var(--ink-muted); cursor: pointer;
  padding: 7px 14px; border-radius: 7px; font-size: 13px; font-weight: 600;
}
.ink-tab-btn[aria-selected="true"] {
  background: var(--ink-surface); color: var(--ink-text-strong);
  box-shadow: 0 1px 2px rgba(0,0,0,0.08);
}
.ink-code-block {
  background: #141311; color: #f6f1e8; border-radius: 10px;
  padding: 14px 16px; font-family: var(--ink-font-mono); font-size: 13px;
  overflow-x: auto; border: 1px solid #2f2c28;
}

/* Legal Prose */
.ink-legal-layout { display: grid; grid-template-columns: 220px minmax(0, 1fr); gap: 40px; align-items: start; }
.ink-legal-nav { position: sticky; top: 84px; display: grid; gap: 4px; }
.ink-legal-nav a {
  padding: 8px 12px; border-radius: 8px; text-decoration: none; font-size: 13.5px; color: var(--ink-text-soft);
}
.ink-legal-nav a[aria-current="page"], .ink-legal-nav a:hover {
  background: var(--ink-sunken); color: var(--ink-text-strong); font-weight: 600;
}
.ink-prose h1, .ink-prose h2, .ink-prose h3 { color: var(--ink-text-strong); letter-spacing: -0.02em; margin-top: 28px; }
.ink-prose p, .ink-prose li { color: var(--ink-text-soft); }
.ink-prose a { color: var(--ink-cobalt); }

/* FAQ */
.ink-faq { display: grid; gap: 12px; }
.ink-faq details {
  background: var(--ink-surface); border: 1px solid var(--ink-border);
  border-radius: var(--ink-radius-md); padding: 16px 20px;
}
.ink-faq summary { cursor: pointer; font-weight: 600; color: var(--ink-text-strong); }
.ink-faq details p { margin: 10px 0 0; color: var(--ink-text-soft); font-size: 14.5px; }

/* Footer */
.ink-footer { background: #0f0e0d; color: #e5ddd2; padding: 64px 0 40px; }
.ink-footer-grid { display: grid; grid-template-columns: 1.5fr repeat(3, minmax(0, 1fr)); gap: 36px; }
.ink-footer h4 {
  margin: 0 0 12px; font-family: var(--ink-font-mono); font-size: 11px;
  letter-spacing: 0.1em; text-transform: uppercase; color: rgba(229, 221, 210, 0.55);
}
.ink-footer ul { list-style: none; padding: 0; margin: 0; display: grid; gap: 8px; font-size: 14px; }
.ink-footer a { text-decoration: none; color: rgba(229, 221, 210, 0.82); }
.ink-footer a:hover { color: #ffffff; }
.ink-footer-bottom {
  margin-top: 44px; padding-top: 20px; border-top: 1px solid rgba(255, 255, 255, 0.12);
  display: flex; justify-content: space-between; align-items: center; gap: 16px; flex-wrap: wrap;
  font-size: 13px; color: rgba(229, 221, 210, 0.58);
}

@media (max-width: 860px) {
  .ink-hero-grid, .ink-grid-2, .ink-grid-3, .ink-legal-layout, .ink-footer-grid, .ink-release-row {
    grid-template-columns: 1fr;
  }
  .ink-legal-nav { position: static; }
}
"#;
