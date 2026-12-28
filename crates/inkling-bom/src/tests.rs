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
                source: Some("registry+https://github.com/rust-lang/crates.io-index".to_owned()),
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
