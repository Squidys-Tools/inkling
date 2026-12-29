//! Content-hashed CSS/JS asset emission, recursive media copy, `robots.txt`, and `sitemap.xml`.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use inkling_site_content::changelog::STABLE_RELEASES;
use inkling_web_ui::css::build_stylesheet;
use inkling_web_ui::layout::SITE_CLIENT_JS;
use sha2::{Digest, Sha256};

fn short_hash(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(8);
    for b in &digest[..4] {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Emits content-hashed `/assets/site-<hash>.css` and `/assets/site-<hash>.js`.
pub fn emit_hashed_assets(out_dir: &Path) -> Result<(String, String), String> {
    let assets_dir = out_dir.join("assets");
    fs::create_dir_all(&assets_dir).map_err(|e| format!("mkdir assets: {e}"))?;

    let css = build_stylesheet();
    let css_name = format!("site-{}.css", short_hash(css.as_bytes()));
    fs::write(assets_dir.join(&css_name), css).map_err(|e| format!("write css: {e}"))?;

    let js_name = format!("site-{}.js", short_hash(SITE_CLIENT_JS.as_bytes()));
    fs::write(assets_dir.join(&js_name), SITE_CLIENT_JS).map_err(|e| format!("write js: {e}"))?;

    Ok((format!("/assets/{css_name}"), format!("/assets/{js_name}")))
}

/// Recursively copies static media files (`.webp`, `.woff2`, `.svg`, etc.) into `dst`.
pub fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("mkdir {}: {e}", dst.display()))?;
    for entry in fs::read_dir(src).map_err(|e| format!("readdir {}: {e}", src.display()))? {
        let entry = entry.map_err(|e| format!("dir entry: {e}"))?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir_recursive(&path, &target)?;
        } else {
            fs::copy(&path, &target).map_err(|e| format!("copy {}: {e}", path.display()))?;
        }
    }
    Ok(())
}

/// Emits `robots.txt` and `sitemap.xml` listing public non-gated routes.
pub fn emit_robots_and_sitemap(out_dir: &Path) -> Result<(), String> {
    fs::write(
        out_dir.join("robots.txt"),
        "User-agent: *\nAllow: /\nSitemap: https://getinkling.dev/sitemap.xml\n",
    )
    .map_err(|e| format!("write robots.txt: {e}"))?;

    let mut urls = vec![
        "/".to_owned(),
        "/features".to_owned(),
        "/download".to_owned(),
        "/changelog".to_owned(),
        "/about".to_owned(),
        "/credits".to_owned(),
    ];
    for rel in STABLE_RELEASES {
        urls.push(format!("/changelog/{}", rel.version));
    }

    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for u in urls {
        let _ = writeln!(xml, "  <url><loc>https://getinkling.dev{u}</loc></url>");
    }
    xml.push_str("</urlset>\n");
    fs::write(out_dir.join("sitemap.xml"), xml).map_err(|e| format!("write sitemap.xml: {e}"))?;
    Ok(())
}
