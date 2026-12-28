//! Deterministic Rust Software Bill of Materials (BOM) generator for Inkling,
//! parsing `Cargo.lock` and workspace `Cargo.toml` metadata with zero extra runtime dependencies.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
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
    pub fn from_components(app_version: impl Into<String>, raw: Vec<BomComponent>) -> Self {
        let mut deduped: BTreeMap<(String, String, String), BomComponent> = BTreeMap::new();
        for raw_comp in raw {
            let ecosystem = raw_comp.ecosystem.trim().to_ascii_lowercase();
            let name = raw_comp.name.trim().to_owned();
            let version = raw_comp.version.trim().to_owned();
            let license = normalize_spdx_license(&raw_comp.license);
            let purl = if raw_comp.purl.trim().is_empty() {
                format_purl(&ecosystem, &name, &version)
            } else {
                raw_comp.purl
            };
            let comp = BomComponent {
                name,
                version,
                ecosystem,
                license,
                source: raw_comp.source,
                checksum: raw_comp.checksum,
                purl,
            };
            let key = (
                comp.ecosystem.clone(),
                comp.name.clone(),
                comp.version.clone(),
            );
            match deduped.get_mut(&key) {
                Some(existing) => {
                    if existing.license == UNKNOWN_LICENSE && comp.license != UNKNOWN_LICENSE {
                        existing.license = comp.license;
                    }
                    if existing.source.is_none() && comp.source.is_some() {
                        existing.source = comp.source;
                    }
                    if existing.checksum.is_none() && comp.checksum.is_some() {
                        existing.checksum = comp.checksum;
                    }
                }
                None => {
                    deduped.insert(key, comp);
                }
            }
        }

        let mut ecosystems_set: BTreeSet<String> = BTreeSet::new();
        let mut license_summary: BTreeMap<String, usize> = BTreeMap::new();
        let mut components = Vec::with_capacity(deduped.len());
        for (_, comp) in deduped {
            ecosystems_set.insert(comp.ecosystem.clone());
            *license_summary.entry(comp.license.clone()).or_insert(0) += 1;
            components.push(comp);
        }

        Self {
            schema_version: BOM_SCHEMA_VERSION,
            app_version: app_version.into(),
            ecosystems: ecosystems_set.into_iter().collect(),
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

    // Split legacy `/` disjunctions while preserving explicit `OR` / `AND` operators.
    let expanded = trimmed.replace('/', " OR ");
    let mut out = String::with_capacity(expanded.len());
    for (idx, token) in expanded.split_whitespace().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        out.push_str(canonical_spdx_token(token));
    }
    if out.is_empty() {
        UNKNOWN_LICENSE.to_owned()
    } else {
        out
    }
}

#[must_use]
fn canonical_spdx_token(token: &str) -> &str {
    if token.eq_ignore_ascii_case("or") {
        return "OR";
    }
    if token.eq_ignore_ascii_case("and") {
        return "AND";
    }
    if token.eq_ignore_ascii_case("with") {
        return "WITH";
    }
    if token.eq_ignore_ascii_case("mit") {
        return "MIT";
    }
    if token.eq_ignore_ascii_case("apache-2.0")
        || token.eq_ignore_ascii_case("apache2")
        || token.eq_ignore_ascii_case("apache-2")
    {
        return "Apache-2.0";
    }
    if token.eq_ignore_ascii_case("bsd-2-clause") || token.eq_ignore_ascii_case("bsd-2") {
        return "BSD-2-Clause";
    }
    if token.eq_ignore_ascii_case("bsd-3-clause") || token.eq_ignore_ascii_case("bsd-3") {
        return "BSD-3-Clause";
    }
    if token.eq_ignore_ascii_case("isc") {
        return "ISC";
    }
    if token.eq_ignore_ascii_case("mpl-2.0") {
        return "MPL-2.0";
    }
    if token.eq_ignore_ascii_case("unlicense") {
        return "Unlicense";
    }
    if token.eq_ignore_ascii_case("zlib") {
        return "Zlib";
    }
    if token.eq_ignore_ascii_case("0bsd") {
        return "0BSD";
    }
    if token.eq_ignore_ascii_case("cc0-1.0") {
        return "CC0-1.0";
    }
    token
}

/// Parses all `[[package]]` stanzas from a `Cargo.lock` document deterministically.
pub fn parse_cargo_lock(contents: &str) -> Result<Vec<LockPackage>, BomError> {
    let mut packages = Vec::new();
    let mut in_package = false;
    let mut name: Option<String> = None;
    let mut version: Option<String> = None;
    let mut source: Option<String> = None;
    let mut checksum: Option<String> = None;

    let flush = |packages: &mut Vec<LockPackage>,
                 name: &mut Option<String>,
                 version: &mut Option<String>,
                 source: &mut Option<String>,
                 checksum: &mut Option<String>|
     -> Result<(), BomError> {
        let Some(pkg_name) = name.take() else {
            return Err(BomError::InvalidLockfile(
                "[[package]] entry missing `name`".to_owned(),
            ));
        };
        let Some(pkg_version) = version.take() else {
            return Err(BomError::InvalidLockfile(format!(
                "[[package]] entry `{pkg_name}` missing `version`"
            )));
        };
        packages.push(LockPackage {
            name: pkg_name,
            version: pkg_version,
            source: source.take(),
            checksum: checksum.take(),
        });
        Ok(())
    };

    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[package]]" {
            if in_package {
                flush(
                    &mut packages,
                    &mut name,
                    &mut version,
                    &mut source,
                    &mut checksum,
                )?;
            }
            in_package = true;
            continue;
        }
        if line.starts_with('[') {
            if in_package {
                flush(
                    &mut packages,
                    &mut name,
                    &mut version,
                    &mut source,
                    &mut checksum,
                )?;
                in_package = false;
            }
            continue;
        }
        if !in_package {
            continue;
        }
        if let Some((key, val)) = parse_toml_string_assignment(line) {
            match key {
                "name" => name = Some(val),
                "version" => version = Some(val),
                "source" => source = Some(val),
                "checksum" => checksum = Some(val),
                _ => {}
            }
        }
    }

    if in_package {
        flush(
            &mut packages,
            &mut name,
            &mut version,
            &mut source,
            &mut checksum,
        )?;
    }

    Ok(packages)
}

/// Parses `[workspace]` members and `[workspace.package]` version/license from root `Cargo.toml`.
pub fn parse_workspace_metadata(contents: &str) -> Result<WorkspaceMetadata, BomError> {
    let mut section = String::new();
    let mut version: Option<String> = None;
    let mut license: Option<String> = None;
    let mut members: Vec<String> = Vec::new();
    let mut in_members_array = false;

    for raw_line in contents.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            line.trim_matches(['[', ']'])
                .trim()
                .clone_into(&mut section);
            in_members_array = false;
            continue;
        }

        if section == "workspace" {
            if in_members_array {
                extract_quoted_items(line, &mut members);
                if line.contains(']') {
                    in_members_array = false;
                }
            } else if let Some(rest) = line.strip_prefix("members")
                && let Some((_, rhs)) = rest.split_once('=')
            {
                extract_quoted_items(rhs, &mut members);
                if !rhs.contains(']') {
                    in_members_array = true;
                }
            }
        } else if section == "workspace.package"
            && let Some((key, val)) = parse_toml_string_assignment(line)
        {
            match key {
                "version" => version = Some(val),
                "license" => license = Some(val),
                _ => {}
            }
        }
    }

    let app_version = version.ok_or_else(|| {
        BomError::InvalidManifest("missing `[workspace.package].version`".to_owned())
    })?;
    let normalized_license = license
        .as_deref()
        .map_or_else(|| UNKNOWN_LICENSE.to_owned(), normalize_spdx_license);

    Ok(WorkspaceMetadata {
        version: app_version,
        license: normalized_license,
        members,
    })
}

/// Generates a deterministic [`BomDocument`] from `<workspace_root>/Cargo.toml` and
/// `<workspace_root>/Cargo.lock`, filtering out internal workspace crates.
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

    let components = packages
        .into_iter()
        .filter(LockPackage::is_external)
        .map(|pkg| {
            let purl = format_purl("cargo", &pkg.name, &pkg.version);
            BomComponent {
                name: pkg.name,
                version: pkg.version,
                ecosystem: "cargo".to_owned(),
                license: UNKNOWN_LICENSE.to_owned(),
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

fn strip_toml_comment(line: &str) -> &str {
    let mut in_quotes = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_quotes => escaped = true,
            '"' => in_quotes = !in_quotes,
            '#' if !in_quotes => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn parse_toml_string_assignment(line: &str) -> Option<(&str, String)> {
    let (lhs, rhs) = line.split_once('=')?;
    let key = lhs.trim();
    let value_raw = rhs.trim();
    let inner = value_raw.strip_prefix('"')?.strip_suffix('"')?;
    Some((key, unescape_toml_basic_string(inner)))
}

fn unescape_toml_basic_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') | None => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn extract_quoted_items(segment: &str, out: &mut Vec<String>) {
    let mut chars = segment.chars();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            let mut item = String::new();
            for inner in chars.by_ref() {
                if inner == '"' {
                    break;
                }
                item.push(inner);
            }
            if !item.is_empty() {
                out.push(item);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::tempdir;

    #[test]
    fn parses_cargo_lock_extracting_external_packages_and_filtering_workspace_crates() {
        let sample = r#"
# Auto-generated
version = 4

[[package]]
name = "inkling-core"
version = "0.1.1"
dependencies = [
 "serde",
]

[[package]]
name = "serde"
version = "1.0.230"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "abc123"

[[package]]
name = "custom-git-dep"
version = "0.4.0"
source = "git+https://github.com/example/dep#deadbeef"
"#;
        let pkgs = parse_cargo_lock(sample).expect("parse lockfile");
        assert_eq!(pkgs.len(), 3);
        assert!(!pkgs[0].is_external());
        assert!(pkgs[1].is_external());
        assert_eq!(pkgs[1].checksum.as_deref(), Some("abc123"));
        assert!(pkgs[2].is_external());
        assert!(pkgs[2].checksum.is_none());

        let external: Vec<&str> = pkgs
            .iter()
            .filter(|p| p.is_external())
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(external, vec!["serde", "custom-git-dep"]);
    }

    #[test]
    fn rejects_malformed_lockfile_stanza_missing_version() {
        let bad = "[[package]]\nname = \"broken\"\n";
        assert!(matches!(
            parse_cargo_lock(bad),
            Err(BomError::InvalidLockfile(_))
        ));
    }

    #[test]
    fn normalizes_spdx_expressions_and_aliases() {
        assert_eq!(
            normalize_spdx_license("MIT/Apache-2.0"),
            "MIT OR Apache-2.0"
        );
        assert_eq!(
            normalize_spdx_license("mit or apache2"),
            "MIT OR Apache-2.0"
        );
        assert_eq!(normalize_spdx_license("bsd-3"), "BSD-3-Clause");
        assert_eq!(normalize_spdx_license("bsd-2"), "BSD-2-Clause");
        assert_eq!(normalize_spdx_license("  "), UNKNOWN_LICENSE);
        assert_eq!(normalize_spdx_license(""), UNKNOWN_LICENSE);
    }

    #[test]
    fn deduplicates_sorts_deterministically_and_summarizes_licenses() {
        let doc = BomDocument::from_components(
            "0.1.1",
            vec![
                BomComponent {
                    name: "zeta".to_owned(),
                    version: "1.0.0".to_owned(),
                    ecosystem: "Cargo".to_owned(),
                    license: "MIT/Apache-2.0".to_owned(),
                    source: None,
                    checksum: None,
                    purl: String::new(),
                },
                BomComponent {
                    name: "alpha".to_owned(),
                    version: "2.0.0".to_owned(),
                    ecosystem: "cargo".to_owned(),
                    license: String::new(),
                    source: None,
                    checksum: None,
                    purl: String::new(),
                },
                BomComponent {
                    name: "alpha".to_owned(),
                    version: "2.0.0".to_owned(),
                    ecosystem: "cargo".to_owned(),
                    license: "mit".to_owned(),
                    source: Some(
                        "registry+https://github.com/rust-lang/crates.io-index".to_owned(),
                    ),
                    checksum: Some("sha256deadbeef".to_owned()),
                    purl: String::new(),
                },
            ],
        );

        assert_eq!(doc.schema_version, BOM_SCHEMA_VERSION);
        assert_eq!(doc.app_version, "0.1.1");
        assert_eq!(doc.ecosystems, vec!["cargo"]);
        assert_eq!(doc.components.len(), 2);
        assert_eq!(doc.components[0].name, "alpha");
        assert_eq!(doc.components[0].license, "MIT");
        assert_eq!(doc.components[0].purl, "pkg:cargo/alpha@2.0.0");
        assert_eq!(
            doc.components[0].checksum.as_deref(),
            Some("sha256deadbeef")
        );
        assert_eq!(doc.components[1].name, "zeta");
        assert_eq!(doc.components[1].license, "MIT OR Apache-2.0");
        assert_eq!(doc.license_summary.get("MIT"), Some(&1));
        assert_eq!(doc.license_summary.get("MIT OR Apache-2.0"), Some(&1));
    }

    #[test]
    fn generates_and_writes_deterministic_bom_for_real_workspace() {
        let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let workspace_root = crate_dir
            .parent()
            .and_then(Path::parent)
            .expect("workspace root");

        let doc = generate_workspace_bom(workspace_root).expect("generate workspace bom");
        assert_eq!(doc.schema_version, 1);
        assert_ne!(doc.app_version, "");
        assert_eq!(doc.ecosystems, vec!["cargo"]);
        assert_ne!(doc.components.len(), 0);
        // Internal workspace crates must be excluded from external BOM components.
        assert!(
            !doc.components.iter().any(|c| c.name == "inkling-core"),
            "workspace crate should not appear as external dependency"
        );
        assert!(
            doc.components.iter().any(|c| c.name == "serde"),
            "serde must appear in external BOM components"
        );

        // Verify deterministic round-trip JSON output.
        let dir = tempdir().expect("tempdir");
        let out_path = dir.path().join("bom.json");
        write_bom_json(&doc, &out_path).expect("write bom");
        let raw = fs::read_to_string(&out_path).expect("read bom");
        let parsed: BomDocument = serde_json::from_str(&raw).expect("parse bom");
        assert_eq!(parsed, doc);
    }
}
