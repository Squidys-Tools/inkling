//! Pure-Rust static site generator for `getinkling.dev` producing clean HTML5 pages,
//! content-hashed CSS/JS assets, real build-time `inkling-bom` SPDX license tables,
//! and optional Vercel Build Output v3 packaging.

#![forbid(unsafe_code)]

pub mod assets;
pub mod pages;

use std::fs;
use std::path::{Path, PathBuf};

use inkling_bom::{BOM_SCHEMA_VERSION, BomDocument};
use inkling_site_content::REPOSITORY_URL;
use inkling_site_content::changelog::STABLE_RELEASES;
use inkling_site_content::legal::LEGAL_DOCS;
use inkling_web_ui::{PageMeta, PageShell, render_page};

/// Build options for [`generate_site`].
#[derive(Debug, Clone)]
pub struct SiteBuildOptions {
    pub out_dir: PathBuf,
    pub workspace_root: PathBuf,
    pub media_dir: Option<PathBuf>,
}

/// Summary of generated static site artifacts.
#[derive(Debug, Clone)]
pub struct SiteBuildReport {
    pub pages_written: usize,
    pub css_href: String,
    pub js_href: String,
    pub bom_components: usize,
}

/// Generates the complete `getinkling.dev` static site into `opts.out_dir`.
#[allow(clippy::too_many_lines)]
pub fn generate_site(opts: &SiteBuildOptions) -> Result<SiteBuildReport, String> {
    if opts.out_dir.exists() {
        fs::remove_dir_all(&opts.out_dir).map_err(|e| format!("clean out_dir: {e}"))?;
    }
    fs::create_dir_all(&opts.out_dir).map_err(|e| format!("create out_dir: {e}"))?;

    let (css_href, js_href) = assets::emit_hashed_assets(&opts.out_dir)?;

    if let Some(ref media_src) = opts.media_dir
        && media_src.exists()
    {
        assets::copy_dir_recursive(media_src, &opts.out_dir.join("media"))?;
    }

    let bom = inkling_bom::generate_workspace_bom(&opts.workspace_root).unwrap_or(BomDocument {
        schema_version: BOM_SCHEMA_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        ecosystems: Vec::new(),
        components: Vec::new(),
        license_summary: std::collections::BTreeMap::new(),
    });

    let shell = PageShell {
        css_href: css_href.clone(),
        js_href: js_href.clone(),
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        repository_url: REPOSITORY_URL.to_owned(),
    };

    let mut pages_written = 0_usize;
    let mut emit = |rel_path: &str, meta: PageMeta, markup: maud::Markup| -> Result<(), String> {
        let html_doc = render_page(&meta, &shell, &markup).into_string();
        let target = opts.out_dir.join(rel_path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
        fs::write(&target, html_doc).map_err(|e| format!("write {}: {e}", target.display()))?;
        pages_written += 1;
        Ok(())
    };

    emit(
        "index.html",
        PageMeta {
            title: "Inkling — A calm, local-first personal library".to_owned(),
            description: "Keep articles, notes, quotes, books, and files in one local-first native Rust desktop app.".to_owned(),
            canonical_path: "/".to_owned(),
            cloud_gated: false,
        },
        pages::home_page(),
    )?;

    emit(
        "features/index.html",
        PageMeta {
            title: "Features · Inkling".to_owned(),
            description: "Piles, Trails, offline FTS5 + semantic search, OCR, editorial reader, and local MCP.".to_owned(),
            canonical_path: "/features".to_owned(),
            cloud_gated: false,
        },
        pages::features_page(),
    )?;

    emit(
        "download/index.html",
        PageMeta {
            title: "Download · Inkling".to_owned(),
            description: "Download Inkling for macOS, Windows, and Linux. Free and MIT-licensed."
                .to_owned(),
            canonical_path: "/download".to_owned(),
            cloud_gated: false,
        },
        pages::download_page(&shell.app_version),
    )?;

    emit(
        "changelog/index.html",
        PageMeta {
            title: "What’s new · Inkling".to_owned(),
            description: "Stable release notes for Inkling.".to_owned(),
            canonical_path: "/changelog".to_owned(),
            cloud_gated: false,
        },
        pages::changelog_index_page(),
    )?;

    for release in STABLE_RELEASES {
        emit(
            &format!("changelog/{}/index.html", release.version),
            PageMeta {
                title: format!("v{} · What’s new · Inkling", release.version),
                description: release.summary.to_owned(),
                canonical_path: format!("/changelog/{}", release.version),
                cloud_gated: false,
            },
            pages::changelog_version_page(release),
        )?;
    }

    emit(
        "about/index.html",
        PageMeta {
            title: "About · Inkling".to_owned(),
            description: "Why Inkling is local-first, open source, and built natively in Rust."
                .to_owned(),
            canonical_path: "/about".to_owned(),
            cloud_gated: false,
        },
        pages::about_page(),
    )?;

    emit(
        "credits/index.html",
        PageMeta {
            title: "Credits · Inkling".to_owned(),
            description: "Image and artwork attributions for Inkling.".to_owned(),
            canonical_path: "/credits".to_owned(),
            cloud_gated: false,
        },
        pages::credits_page(),
    )?;

    emit(
        "cloud/index.html",
        PageMeta {
            title: "Inkling Cloud · Inkling".to_owned(),
            description: "Encrypted cross-device sync, web access, and fragment-encrypted shared Pile and Trail links.".to_owned(),
            canonical_path: "/cloud".to_owned(),
            cloud_gated: true,
        },
        pages::cloud_page(),
    )?;

    emit(
        "pricing/index.html",
        PageMeta {
            title: "Pricing · Inkling".to_owned(),
            description: "Free forever on desktop, optional encrypted sync with Inkling Cloud."
                .to_owned(),
            canonical_path: "/pricing".to_owned(),
            cloud_gated: true,
        },
        pages::pricing_page(),
    )?;

    emit(
        "security/index.html",
        PageMeta {
            title: "Security · Inkling".to_owned(),
            description:
                "Local-first architecture, zero-knowledge E2EE, and vulnerability reporting."
                    .to_owned(),
            canonical_path: "/security".to_owned(),
            cloud_gated: true,
        },
        pages::security_page(),
    )?;

    emit(
        "legal/index.html",
        PageMeta {
            title: "Legal · Inkling".to_owned(),
            description:
                "Privacy policy, terms of service, acceptable use, and open source licenses."
                    .to_owned(),
            canonical_path: "/legal".to_owned(),
            cloud_gated: true,
        },
        pages::legal_index_page(),
    )?;

    for doc in LEGAL_DOCS {
        let bom_opt = (doc.slug == "open-source").then_some(&bom);
        emit(
            &format!("legal/{}/index.html", doc.slug),
            PageMeta {
                title: format!("{} · Inkling", doc.label),
                description: doc.summary.to_owned(),
                canonical_path: doc.path.to_owned(),
                cloud_gated: true,
            },
            pages::legal_doc_page(doc, bom_opt),
        )?;
    }

    emit(
        "404.html",
        PageMeta {
            title: "Page not found · Inkling".to_owned(),
            description: "The requested page could not be found.".to_owned(),
            canonical_path: "/404".to_owned(),
            cloud_gated: false,
        },
        pages::not_found_page(),
    )?;

    // Legacy /privacy path redirects cleanly to /legal/privacy.
    let redirect_html = r#"<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><meta http-equiv="refresh" content="0;url=/legal/privacy"><link rel="canonical" href="https://getinkling.dev/legal/privacy"><title>Redirecting…</title></head><body><p>Moved to <a href="/legal/privacy">/legal/privacy</a>.</p></body></html>"#;
    let privacy_dir = opts.out_dir.join("privacy");
    fs::create_dir_all(&privacy_dir).map_err(|e| format!("mkdir privacy: {e}"))?;
    fs::write(privacy_dir.join("index.html"), redirect_html)
        .map_err(|e| format!("write privacy redirect: {e}"))?;
    pages_written += 1;

    assets::emit_robots_and_sitemap(&opts.out_dir)?;

    Ok(SiteBuildReport {
        pages_written,
        css_href,
        js_href,
        bom_components: bom.components.len(),
    })
}

/// Resolves the default bundled static media directory relative to `workspace_root`.
#[must_use]
pub fn default_media_dir(workspace_root: &Path) -> PathBuf {
    workspace_root.join("crates/inkling-site/static/media")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_all_routes_with_real_bom_and_no_placeholders() {
        let dir = tempfile::tempdir().expect("tempdir");
        let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("workspace root")
            .to_path_buf();

        let report = generate_site(&SiteBuildOptions {
            out_dir: dir.path().to_path_buf(),
            workspace_root,
            media_dir: None,
        })
        .expect("generate site");

        assert!(report.pages_written >= 21);
        assert!(dir.path().join("index.html").exists());
        assert!(dir.path().join("download/index.html").exists());
        assert!(dir.path().join("changelog/0.2.0/index.html").exists());
        assert!(dir.path().join("legal/open-source/index.html").exists());
        assert!(dir.path().join("404.html").exists());

        let oss = fs::read_to_string(dir.path().join("legal/open-source/index.html"))
            .expect("read open-source html");
        assert!(
            !oss.contains("[Generated at release]"),
            "open-source page must replace release placeholder with real BOM inventory"
        );
        assert!(oss.contains("pkg:cargo/"));
    }
}
