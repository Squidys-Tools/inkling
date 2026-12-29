//! Rebuilds all Inkling Rust/WASM crates for `wasm32-unknown-unknown` and stages them
//! into `packages/inkling-wasm/wasm/`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::TaskError;

pub(crate) const WASM_CRATES: &[&str] = &[
    "inkling-pixels-wasm",
    "inkling-mascot-wasm",
    "inkling-goo-wasm",
    "inkling-layout-wasm",
    "inkling-search-wasm",
];

pub(crate) fn build_all(root: &Path) -> Result<(), TaskError> {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(root).args([
        "build",
        "--target",
        "wasm32-unknown-unknown",
        "--profile",
        "wasm-release",
    ]);
    for crate_name in WASM_CRATES {
        cmd.args(["-p", crate_name]);
    }
    let status = cmd.status()?;
    if !status.success() {
        return Err(TaskError::Message(format!(
            "cargo wasm build failed with status {status}"
        )));
    }

    let target_dir =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    let out_dir = root.join("packages/inkling-wasm/wasm");
    fs::create_dir_all(&out_dir)?;

    for crate_name in WASM_CRATES {
        let filename = format!("{}.wasm", crate_name.replace('-', "_"));
        let src = target_dir
            .join("wasm32-unknown-unknown/wasm-release")
            .join(&filename);
        let dst = out_dir.join(&filename);
        fs::copy(&src, &dst)?;
        let bytes = fs::metadata(&dst)?.len();
        #[allow(clippy::cast_precision_loss)]
        let kb = bytes as f64 / 1024.0;
        println!("  copied {filename} ({kb:.1} KB)");
    }
    Ok(())
}
