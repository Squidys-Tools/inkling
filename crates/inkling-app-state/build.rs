//! Generates a deterministic build-time Software Bill of Materials (`bom.json`)
//! from the workspace `Cargo.lock` and root `Cargo.toml` via `inkling-bom`.

use std::env;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf();

    println!(
        "cargo:rerun-if-changed={}",
        workspace_root.join("Cargo.lock").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        workspace_root.join("Cargo.toml").display()
    );

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let bom_path = out_dir.join("bom.json");
    let doc = inkling_bom::generate_workspace_bom(&workspace_root)
        .expect("generate workspace BOM at build time");
    inkling_bom::write_bom_json(&doc, &bom_path).expect("write bom.json to OUT_DIR");
}
