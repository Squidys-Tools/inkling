//! Rebuilds all Inkling Rust/WASM crates for `wasm32-unknown-unknown` and stages them
//! into `packages/inkling-wasm/wasm/` and `packages/inkling-wasm/demo/`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::TaskError;

const RUNE_WEB_FONTS: &[&str] = &[
    "Inter-Regular.ttf",
    "Inter-Medium.ttf",
    "Inter-SemiBold.ttf",
];

pub(crate) const WASM_CRATES: &[&str] = &[
    "inkling-pixels-wasm",
    "inkling-mascot-wasm",
    "inkling-goo-wasm",
    "inkling-layout-wasm",
    "inkling-search-wasm",
];

const DEMO_WASM_CRATE: &str = "inkling-demo-wasm";

pub(crate) fn build_all(root: &Path) -> Result<(), TaskError> {
    let target_dir =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    build_standalone_modules(root, &target_dir)?;
    build_demo_island(root, &target_dir)?;
    Ok(())
}

fn build_standalone_modules(root: &Path, target_dir: &Path) -> Result<(), TaskError> {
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

/// Builds `inkling-demo-wasm` in its own cargo invocation (so standalone `wasm-exports`
/// features are not unified across its library dependencies) and generates browser bindings
/// into `packages/inkling-wasm/demo/` via `wasm-bindgen`.
fn build_demo_island(root: &Path, target_dir: &Path) -> Result<(), TaskError> {
    let status = Command::new("cargo")
        .current_dir(root)
        .args([
            "build",
            "--target",
            "wasm32-unknown-unknown",
            "--profile",
            "wasm-release",
            "-p",
            DEMO_WASM_CRATE,
        ])
        .status()?;
    if !status.success() {
        return Err(TaskError::Message(format!(
            "cargo wasm build for {DEMO_WASM_CRATE} failed with status {status}"
        )));
    }

    let wasm_path = target_dir
        .join("wasm32-unknown-unknown/wasm-release")
        .join("inkling_demo_wasm.wasm");
    let out_dir = root.join("packages/inkling-wasm/demo");
    if out_dir.exists() {
        fs::remove_dir_all(&out_dir)?;
    }
    fs::create_dir_all(&out_dir)?;

    let bindgen_status = Command::new("wasm-bindgen")
        .current_dir(root)
        .args(["--target", "web", "--out-dir"])
        .arg(&out_dir)
        .args(["--out-name", "inkling_demo_wasm"])
        .arg(&wasm_path)
        .status()
        .map_err(|err| {
            TaskError::Message(format!(
                "failed to run wasm-bindgen (install wasm-bindgen-cli matching Cargo.lock): {err}"
            ))
        })?;
    if !bindgen_status.success() {
        return Err(TaskError::Message(format!(
            "wasm-bindgen failed with status {bindgen_status}"
        )));
    }

    let bg_wasm = out_dir.join("inkling_demo_wasm_bg.wasm");
    let bytes = fs::metadata(&bg_wasm)?.len();
    #[allow(clippy::cast_precision_loss)]
    let mb = bytes as f64 / (1024.0 * 1024.0);
    println!("  generated inkling_demo_wasm_bg.wasm ({mb:.2} MB)");
    copy_rune_web_fonts(root, &out_dir)?;
    Ok(())
}

/// Copies Rune's full Inter web font faces from the resolved `rune-text-fonts` crate
/// alongside `inkling_demo_wasm.js` so Vite serves them next to the JS bundle.
fn copy_rune_web_fonts(root: &Path, out_dir: &Path) -> Result<(), TaskError> {
    let output = Command::new("cargo")
        .current_dir(root)
        .args([
            "metadata",
            "--format-version",
            "1",
            "--filter-platform",
            "wasm32-unknown-unknown",
        ])
        .output()?;
    if !output.status.success() {
        return Err(TaskError::Message(format!(
            "cargo metadata failed while locating Rune web fonts: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    let meta: Value = serde_json::from_slice(&output.stdout)
        .map_err(|err| TaskError::Message(format!("invalid cargo metadata JSON: {err}")))?;
    let fonts_dir = meta
        .get("packages")
        .and_then(Value::as_array)
        .and_then(|packages| {
            packages.iter().find_map(|pkg| {
                let name = pkg.get("name").and_then(Value::as_str)?;
                if name != "rune-text-fonts" {
                    return None;
                }
                let manifest = PathBuf::from(pkg.get("manifest_path").and_then(Value::as_str)?);
                let dir = manifest.parent()?.join("assets/web");
                dir.join(RUNE_WEB_FONTS[0]).is_file().then_some(dir)
            })
        })
        .ok_or_else(|| {
            TaskError::Message(
                "could not locate rune-text-fonts assets/web/Inter-Regular.ttf in cargo metadata"
                    .to_owned(),
            )
        })?;

    for face in RUNE_WEB_FONTS {
        let src = fonts_dir.join(face);
        let dst = out_dir.join(face);
        fs::copy(&src, &dst)?;
        let bytes = fs::metadata(&dst)?.len();
        #[allow(clippy::cast_precision_loss)]
        let kb = bytes as f64 / 1024.0;
        println!("  copied {face} ({kb:.1} KB)");
    }
    Ok(())
}
