//! Canonical HTML document shell (`<head>`, sticky header, main content, cloud gate, footer).

use maud::{DOCTYPE, Markup, PreEscaped, html};

use crate::icons;

/// SEO & document metadata for one rendered HTML page.
#[derive(Debug, Clone)]
pub struct PageMeta {
    pub title: String,
    pub description: String,
    pub canonical_path: String,
    pub cloud_gated: bool,
}

/// Shell configuration passed to [`render_page`].
#[derive(Debug, Clone)]
pub struct PageShell {
    pub css_href: String,
    pub js_href: String,
    pub app_version: String,
    pub repository_url: String,
}

/// Progressive client script exposing `window.inklingTemp.enableCloudPages()` and
/// interactive channel tabs on `/download`.
pub const SITE_CLIENT_JS: &str = r"(function(){
  var KEY = 'inkling:cloud-pages-enabled';
  function isEnabled(){ try { return localStorage.getItem(KEY) === '1'; } catch(e){ return false; } }
  function apply(on){
    if(on){ document.documentElement.setAttribute('data-cloud-pages', '1'); }
    else { document.documentElement.removeAttribute('data-cloud-pages'); }
  }
  function setEnabled(on){
    try { if(on) localStorage.setItem(KEY, '1'); else localStorage.removeItem(KEY); } catch(e){}
    apply(on);
    return on;
  }
  window.inklingTemp = {
    enableCloudPages: function(){ return setEnabled(true); },
    disableCloudPages: function(){ return setEnabled(false); },
    isCloudPagesEnabled: isEnabled
  };
  apply(isEnabled());

  document.addEventListener('DOMContentLoaded', function(){
    document.querySelectorAll('[data-channel-tabs]').forEach(function(group){
      var buttons = group.querySelectorAll('[data-channel-tab]');
      var panels = group.querySelectorAll('[data-channel-panel]');
      buttons.forEach(function(btn){
        btn.addEventListener('click', function(){
          var target = btn.getAttribute('data-channel-tab');
          buttons.forEach(function(b){ b.setAttribute('aria-selected', b === btn ? 'true' : 'false'); });
          panels.forEach(function(p){
            p.hidden = p.getAttribute('data-channel-panel') !== target;
          });
        });
      });
    });
  });
})();
";

/// Renders a complete HTML5 document using Inkling's shared header, footer, and design system.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn render_page(meta: &PageMeta, shell: &PageShell, body: &Markup) -> Markup {
    let canonical = format!("https://getinkling.dev{}", meta.canonical_path);
    let nav_current = |href: &str| {
        if meta.canonical_path == href {
            Some("page")
        } else {
            None
        }
    };

    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (meta.title) }
                meta name="description" content=(meta.description);
                link rel="canonical" href=(canonical);
                meta property="og:title" content=(meta.title);
                meta property="og:description" content=(meta.description);
                meta property="og:url" content=(canonical);
                meta property="og:type" content="website";
                link rel="stylesheet" href=(shell.css_href);
                // Inline bootstrap check so cloud-gated elements never flash before JS loads.
                script {
                    (PreEscaped("try{if(localStorage.getItem('inkling:cloud-pages-enabled')==='1')document.documentElement.setAttribute('data-cloud-pages','1');}catch(e){}"))
                }
            }
            body {
                header class="ink-header" {
                    div class="ink-wrap ink-header-inner" {
                        a class="ink-brand" href="/" {
                            (icons::blot_mark(26))
                            span { "inkling" }
                        }
                        nav class="ink-nav" aria-label="Primary" {
                            a href="/features" aria-current=[nav_current("/features")] { "Features" }
                            a href="/changelog" aria-current=[nav_current("/changelog")] { "What’s new" }
                            a href="/about" aria-current=[nav_current("/about")] { "About" }
                            a href="/cloud" data-cloud-only="1" aria-current=[nav_current("/cloud")] { "Cloud" }
                            a href="/pricing" data-cloud-only="1" aria-current=[nav_current("/pricing")] { "Pricing" }
                            a href="/security" data-cloud-only="1" aria-current=[nav_current("/security")] { "Security" }
                        }
                        div class="ink-header-actions" {
                            a class="ink-btn ink-btn-ghost" href=(shell.repository_url) rel="noreferrer" {
                                "GitHub" (icons::external())
                            }
                            a class="ink-btn ink-btn-primary" href="/download" {
                                (icons::download()) "Download"
                            }
                        }
                    }
                }

                @if meta.cloud_gated {
                    main id="main" data-gated-page="1" {
                        div class="ink-gated-content" { (body) }
                        section class="ink-section ink-gated-fallback" {
                            div class="ink-wrap ink-narrow" {
                                span class="ink-eyebrow" { "404 · Not available yet" }
                                h1 class="ink-h2" { "This page is not published yet." }
                                p { "Inkling for desktop is free, open source, and ready to download today." }
                                div class="ink-cta-row" {
                                    a class="ink-btn ink-btn-primary" href="/" { "Back to home" (icons::arrow_right()) }
                                    a class="ink-btn ink-btn-secondary" href="/download" { (icons::download()) "Download Inkling" }
                                }
                            }
                        }
                    }
                } @else {
                    main id="main" { (body) }
                }

                footer class="ink-footer" {
                    div class="ink-wrap" {
                        div class="ink-footer-grid" {
                            div {
                                a class="ink-brand" href="/" style="color:#f6f1e8;" {
                                    (icons::blot_mark(28))
                                    span { "inkling" }
                                }
                                p style="max-width:30ch;font-size:14px;color:rgba(229,221,210,0.72);margin-top:12px;" {
                                    "A calm, local-first personal library for articles, notes, quotes, books, and files."
                                }
                            }
                            div {
                                h4 { "Product" }
                                ul {
                                    li { a href="/features" { "Features" } }
                                    li { a href="/download" { "Download" } }
                                    li { a href="/changelog" { "What’s new" } }
                                    li data-cloud-only="1" { a href="/cloud" { "Inkling Cloud" } }
                                    li data-cloud-only="1" { a href="/pricing" { "Pricing" } }
                                }
                            }
                            div {
                                h4 { "Project" }
                                ul {
                                    li { a href="/about" { "About" } }
                                    li { a href="/credits" { "Credits" } }
                                    li { a href=(shell.repository_url) rel="noreferrer" { "GitHub" } }
                                    li { a href=(format!("{}/issues", shell.repository_url)) rel="noreferrer" { "Report a bug" } }
                                    li data-cloud-only="1" { a href="/security" { "Security" } }
                                }
                            }
                            div data-cloud-only="1" {
                                h4 { "Legal" }
                                ul {
                                    li { a href="/legal/privacy" { "Privacy Policy" } }
                                    li { a href="/legal/terms" { "Terms of Service" } }
                                    li { a href="/legal/acceptable-use" { "Acceptable Use" } }
                                    li { a href="/legal/copyright" { "Copyright & Takedown" } }
                                    li { a href="/legal/refunds" { "Billing & Refunds" } }
                                    li { a href="/legal/cookies" { "Cookie Notice" } }
                                    li { a href="/legal/subprocessors" { "Subprocessors" } }
                                    li { a href="/legal/open-source" { "Open Source & Licenses" } }
                                    li { a href="/legal/trademarks" { "Trademarks" } }
                                }
                            }
                        }
                        div class="ink-footer-bottom" {
                            span { "Inkling v" (shell.app_version) " · MIT License · Local-first, zero telemetry." }
                            span { "Built in Rust." }
                        }
                    }
                }
                script defer src=(shell.js_href) {}
            }
        }
    }
}
