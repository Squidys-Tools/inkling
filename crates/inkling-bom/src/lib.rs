//! Deterministic Rust Software Bill of Materials (BOM) generator for Inkling,
//! parsing `Cargo.lock` and workspace `Cargo.toml` metadata with zero extra runtime dependencies.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use thiserror::Error;

/// Current JSON schema version emitted by [`BomDocument`].
pub const BOM_SCHEMA_VERSION: u32 = 1;
/// Fallback license tag used when a package does not declare a recognizable SPDX expression.
pub const UNKNOWN_LICENSE: &str = "UNKNOWN";

/// Errors produced while parsing workspace metadata or generating a BOM document.
#[derive(Debug, Error)]
pub enum BomError {
    #[error("i/o error reading or writing `{path}`: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid Cargo.lock format: {0}")]
    InvalidLockfile(String),
    #[error("invalid workspace Cargo.toml metadata: {0}")]
    InvalidManifest(String),
    #[error("json serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

/// A single external software component recorded in the Bill of Materials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BomComponent {
    pub name: String,
    pub version: String,
    pub ecosystem: String,
    pub license: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checksum: Option<String>,
    pub purl: String,
}

/// Top-level deterministic Software Bill of Materials document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BomDocument {
    pub schema_version: u32,
    pub app_version: String,
    pub ecosystems: Vec<String>,
    pub license_summary: BTreeMap<String, usize>,
    pub components: Vec<BomComponent>,
}

/// Parsed workspace metadata extracted from root `Cargo.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceMetadata {
    pub version: String,
    pub license: String,
    pub members: Vec<String>,
}

/// Raw `[[package]]` entry parsed from `Cargo.lock`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockPackage {
    pub name: String,
    pub version: String,
    pub source: Option<String>,
    pub checksum: Option<String>,
}

impl LockPackage {
    /// Returns `true` when the package originates from an external registry or git source
    /// (workspace path crates omit the `source` key in `Cargo.lock`).
    #[must_use]
    pub fn is_external(&self) -> bool {
        self.source.as_deref().is_some_and(|s| !s.trim().is_empty())
    }
}

impl BomDocument {
    /// Builds a normalized, deduplicated, deterministically sorted [`BomDocument`]
    /// from an arbitrary list of [`BomComponent`] entries.
    #[must_use]
    pub fn from_components(app_version: impl Into<String>, mut raw: Vec<BomComponent>) -> Self {
        for comp in &mut raw {
            let eco_trimmed = comp.ecosystem.trim();
            if eco_trimmed.len() == comp.ecosystem.len() {
                comp.ecosystem.make_ascii_lowercase();
            } else {
                comp.ecosystem = eco_trimmed.to_ascii_lowercase();
            }
            let name_trimmed = comp.name.trim();
            if name_trimmed.len() != comp.name.len() {
                comp.name = name_trimmed.to_owned();
            }
            let ver_trimmed = comp.version.trim();
            if ver_trimmed.len() != comp.version.len() {
                comp.version = ver_trimmed.to_owned();
            }
            comp.license = normalize_spdx_license(&comp.license);
            if comp.purl.trim().is_empty() {
                comp.purl = format_purl(&comp.ecosystem, &comp.name, &comp.version);
            }
        }

        // Preserve input order on identical (ecosystem, name, version) keys so earlier
        // records win when coalescing duplicate components.
        raw.sort_by(|a, b| {
            a.ecosystem
                .cmp(&b.ecosystem)
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.version.cmp(&b.version))
        });

        let mut components: Vec<BomComponent> = Vec::with_capacity(raw.len());
        let mut ecosystems: Vec<String> = Vec::with_capacity(4);
        let mut license_summary: BTreeMap<String, usize> = BTreeMap::new();

        for comp in raw {
            if let Some(prev) = components.last_mut()
                && prev.ecosystem == comp.ecosystem
                && prev.name == comp.name
                && prev.version == comp.version
            {
                if prev.license == UNKNOWN_LICENSE && comp.license != UNKNOWN_LICENSE {
                    prev.license = comp.license;
                }
                if prev.source.is_none() && comp.source.is_some() {
                    prev.source = comp.source;
                }
                if prev.checksum.is_none() && comp.checksum.is_some() {
                    prev.checksum = comp.checksum;
                }
                continue;
            }
            if ecosystems.last().map(String::as_str) != Some(comp.ecosystem.as_str()) {
                ecosystems.push(comp.ecosystem.clone());
            }
            components.push(comp);
        }

        for comp in &components {
            if let Some(count) = license_summary.get_mut(comp.license.as_str()) {
                *count += 1;
            } else {
                license_summary.insert(comp.license.clone(), 1);
            }
        }

        Self {
            schema_version: BOM_SCHEMA_VERSION,
            app_version: app_version.into(),
            ecosystems,
            license_summary,
            components,
        }
    }
}

/// Formats a canonical Package URL (`purl`) for an ecosystem/name/version triple.
#[must_use]
pub fn format_purl(ecosystem: &str, name: &str, version: &str) -> String {
    format!("pkg:{}/{name}@{version}", ecosystem.to_ascii_lowercase())
}

/// Normalizes a raw license string into a canonical SPDX expression.
///
/// Converts legacy `/` separators (e.g. `MIT/Apache-2.0`) to `OR`, canonicalizes
/// common license aliases, and returns [`UNKNOWN_LICENSE`] for empty inputs.
#[must_use]
pub fn normalize_spdx_license(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return UNKNOWN_LICENSE.to_owned();
    }
    // O(1) fast path for the most frequent already-canonical Cargo/npm SPDX expressions.
    match trimmed {
        "MIT"
        | "Apache-2.0"
        | "MIT OR Apache-2.0"
        | "Apache-2.0 OR MIT"
        | "BSD-3-Clause"
        | "BSD-2-Clause"
        | "ISC"
        | "MPL-2.0"
        | "Unlicense"
        | "Zlib"
        | "0BSD"
        | "CC0-1.0"
        | "Unicode-3.0"
        | "Apache-2.0 WITH LLVM-exception"
        | "MIT OR Apache-2.0 OR Zlib"
        | "Unlicense OR MIT" => return trimmed.to_owned(),
        _ => {}
    }

    let mut out = String::with_capacity(trimmed.len() + 8);
    let mut wrote_any = false;
    for (part_idx, slash_part) in trimmed.split('/').enumerate() {
        if part_idx > 0 {
            if wrote_any {
                out.push(' ');
            }
            out.push_str("OR");
            wrote_any = true;
        }
        for token in slash_part.split_whitespace() {
            if wrote_any {
                out.push(' ');
            }
            out.push_str(canonical_spdx_token(token));
            wrote_any = true;
        }
    }
    if out.is_empty() {
        UNKNOWN_LICENSE.to_owned()
    } else {
        out
    }
}

#[must_use]
const fn canonical_spdx_token(token: &str) -> &str {
    match token.len() {
        2 if token.eq_ignore_ascii_case("or") => "OR",
        3 => {
            if token.eq_ignore_ascii_case("mit") {
                "MIT"
            } else if token.eq_ignore_ascii_case("and") {
                "AND"
            } else if token.eq_ignore_ascii_case("isc") {
                "ISC"
            } else {
                token
            }
        }
        4 => {
            if token.eq_ignore_ascii_case("with") {
                "WITH"
            } else if token.eq_ignore_ascii_case("zlib") {
                "Zlib"
            } else if token.eq_ignore_ascii_case("0bsd") {
                "0BSD"
            } else {
                token
            }
        }
        5 => {
            if token.eq_ignore_ascii_case("bsd-2") {
                "BSD-2-Clause"
            } else if token.eq_ignore_ascii_case("bsd-3") {
                "BSD-3-Clause"
            } else {
                token
            }
        }
        7 => {
            if token.eq_ignore_ascii_case("mpl-2.0") {
                "MPL-2.0"
            } else if token.eq_ignore_ascii_case("cc0-1.0") {
                "CC0-1.0"
            } else if token.eq_ignore_ascii_case("apache2") {
                "Apache-2.0"
            } else {
                token
            }
        }
        8 if token.eq_ignore_ascii_case("apache-2") => "Apache-2.0",
        9 if token.eq_ignore_ascii_case("unlicense") => "Unlicense",
        10 if token.eq_ignore_ascii_case("apache-2.0") => "Apache-2.0",
        12 => {
            if token.eq_ignore_ascii_case("bsd-2-clause") {
                "BSD-2-Clause"
            } else if token.eq_ignore_ascii_case("bsd-3-clause") {
                "BSD-3-Clause"
            } else {
                token
            }
        }
        _ => token,
    }
}

mod lockfile;
pub use lockfile::{parse_cargo_lock, parse_workspace_metadata};

/// Resolves a crate's SPDX `license = "..."` field from unpacked Cargo registry manifests
/// under `$CARGO_HOME/registry/src/*/<name>-<version>/Cargo.toml` and git checkouts under
/// `$CARGO_HOME/git/checkouts/*/*/`.
fn resolve_registry_license(
    registry_roots: &[std::path::PathBuf],
    git_roots: &[std::path::PathBuf],
    name: &str,
    version: &str,
) -> String {
    let dir_name = format!("{name}-{version}");
    for root in registry_roots {
        let manifest_path = root.join(&dir_name).join("Cargo.toml");
        if let Ok(raw) = fs::read_to_string(&manifest_path)
            && let Some(lic) = extract_package_license(&raw)
        {
            return normalize_spdx_license(&lic);
        }
    }
    for repo_root in git_roots {
        for candidate in [
            repo_root.join("crates").join(name).join("Cargo.toml"),
            repo_root.join(name).join("Cargo.toml"),
            repo_root.join("Cargo.toml"),
        ] {
            if let Ok(raw) = fs::read_to_string(&candidate) {
                if let Some(lic) = extract_package_license(&raw) {
                    return normalize_spdx_license(&lic);
                }
                if raw.contains("license.workspace = true")
                    && let Ok(ws_raw) = fs::read_to_string(repo_root.join("Cargo.toml"))
                    && let Some(lic) = extract_workspace_license(&ws_raw)
                {
                    return normalize_spdx_license(&lic);
                }
            }
        }
    }
    UNKNOWN_LICENSE.to_owned()
}

fn discover_cargo_source_roots() -> (Vec<std::path::PathBuf>, Vec<std::path::PathBuf>) {
    let cargo_home = std::env::var_os("CARGO_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|h| std::path::PathBuf::from(h).join(".cargo"))
        });
    let Some(home) = cargo_home else {
        return (Vec::new(), Vec::new());
    };
    let mut registry_roots = Vec::new();
    if let Ok(entries) = fs::read_dir(home.join("registry").join("src")) {
        registry_roots.extend(entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
        registry_roots.sort();
    }
    let mut git_roots = Vec::new();
    if let Ok(repos) = fs::read_dir(home.join("git").join("checkouts")) {
        for repo in repos.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
            if let Ok(revs) = fs::read_dir(repo) {
                git_roots.extend(revs.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
            }
        }
        git_roots.sort();
    }
    (registry_roots, git_roots)
}

fn extract_section_license(toml_raw: &str, section_header: &str) -> Option<String> {
    let mut in_section = false;
    for line in toml_raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_section = trimmed == section_header;
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("license") {
            let rest = rest.trim_start();
            if let Some(after_eq) = rest.strip_prefix('=') {
                let val = after_eq.trim();
                if let Some(stripped) = val.strip_prefix('"').and_then(|s| s.strip_suffix('"'))
                    && !stripped.trim().is_empty()
                {
                    return Some(stripped.to_owned());
                }
            }
        }
    }
    None
}

fn extract_package_license(toml_raw: &str) -> Option<String> {
    extract_section_license(toml_raw, "[package]")
}

fn extract_workspace_license(toml_raw: &str) -> Option<String> {
    extract_section_license(toml_raw, "[workspace.package]")
}

/// Generates a deterministic [`BomDocument`] from `<workspace_root>/Cargo.toml` and `Cargo.lock`.
///
/// Filters out internal workspace crates and resolves SPDX licenses from Cargo's unpacked
/// registry and git manifests when present.
pub fn generate_workspace_bom(workspace_root: &Path) -> Result<BomDocument, BomError> {
    let manifest_path = workspace_root.join("Cargo.toml");
    let manifest_raw = fs::read_to_string(&manifest_path).map_err(|source| BomError::Io {
        path: manifest_path.display().to_string(),
        source,
    })?;
    let metadata = parse_workspace_metadata(&manifest_raw)?;

    let lock_path = workspace_root.join("Cargo.lock");
    let lock_raw = fs::read_to_string(&lock_path).map_err(|source| BomError::Io {
        path: lock_path.display().to_string(),
        source,
    })?;
    let packages = parse_cargo_lock(&lock_raw)?;
    let (registry_roots, git_roots) = discover_cargo_source_roots();

    let components = packages
        .into_iter()
        .filter(LockPackage::is_external)
        .map(|pkg| {
            let purl = format_purl("cargo", &pkg.name, &pkg.version);
            let license =
                resolve_registry_license(&registry_roots, &git_roots, &pkg.name, &pkg.version);
            BomComponent {
                name: pkg.name,
                version: pkg.version,
                ecosystem: "cargo".to_owned(),
                license,
                source: pkg.source,
                checksum: pkg.checksum,
                purl,
            }
        })
        .collect();

    Ok(BomDocument::from_components(metadata.version, components))
}

/// Serializes `doc` as pretty-printed deterministic JSON with a trailing newline and writes
/// it to `output_path`.
pub fn write_bom_json(doc: &BomDocument, output_path: &Path) -> Result<(), BomError> {
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| BomError::Io {
            path: parent.display().to_string(),
            source,
        })?;
    }
    let mut json = serde_json::to_string_pretty(doc)?;
    json.push('\n');
    fs::write(output_path, json).map_err(|source| BomError::Io {
        path: output_path.display().to_string(),
        source,
    })
}

#[cfg(test)]
mod tests;
