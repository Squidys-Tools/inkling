//! Captures app screenshots into `assets/screenshots/*.webp`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::TaskError;

struct ShotSpec {
    name: &'static str,
    scene: &'static str,
    logical_width: u32,
    logical_height: u32,
}

const SITE_SHOTS: &[ShotSpec] = &[
    ShotSpec {
        name: "library",
        scene: "site-library",
        logical_width: 1088,
        logical_height: 680,
    },
    ShotSpec {
        name: "kyotospace",
        scene: "site-kyotospace",
        logical_width: 1088,
        logical_height: 680,
    },
    ShotSpec {
        name: "searchkyoto",
        scene: "site-searchkyoto",
        logical_width: 1088,
        logical_height: 680,
    },
    ShotSpec {
        name: "reader",
        scene: "site-reader",
        logical_width: 1088,
        logical_height: 680,
    },
    ShotSpec {
        name: "pdf",
        scene: "site-pdf",
        logical_width: 1040,
        logical_height: 700,
    },
    ShotSpec {
        name: "detail",
        scene: "site-detail",
        logical_width: 1040,
        logical_height: 700,
    },
    ShotSpec {
        name: "quote",
        scene: "site-quote",
        logical_width: 1040,
        logical_height: 700,
    },
    ShotSpec {
        name: "add",
        scene: "site-add",
        logical_width: 1040,
        logical_height: 700,
    },
];

pub(crate) fn capture_all(
    root: &Path,
    app_bin_override: Option<&Path>,
    out_dir_override: Option<&Path>,
    profile: &str,
) -> Result<(), TaskError> {
    let app_bin = match app_bin_override {
        Some(path) => path.to_path_buf(),
        None => build_headless_app_bin(root, profile)?,
    };
    let out_dir =
        out_dir_override.map_or_else(|| root.join("assets/screenshots"), Path::to_path_buf);
    fs::create_dir_all(&out_dir)?;

    let stage = tempfile::tempdir()?;
    for spec in SITE_SHOTS {
        let png_path = stage.path().join(format!("{}.png", spec.name));
        let size = format!("{}x{}", spec.logical_width, spec.logical_height);
        let status = Command::new(&app_bin)
            .args([
                "--snap",
                &png_path.to_string_lossy(),
                "--scene",
                spec.scene,
                "--size",
                &size,
                "--scale",
                "2",
                "--settle",
            ])
            .status()?;
        if !status.success() {
            return Err(TaskError::Message(format!(
                "inkling-app --snap failed for scene '{}' with status {status}",
                spec.scene
            )));
        }

        let decoded = image::open(&png_path)?;
        let expected_w = spec.logical_width * 2;
        let expected_h = spec.logical_height * 2;
        if decoded.width() != expected_w || decoded.height() != expected_h {
            return Err(TaskError::Message(format!(
                "scene '{}' rendered {}x{}, expected {expected_w}x{expected_h}",
                spec.scene,
                decoded.width(),
                decoded.height()
            )));
        }

        let webp_path = out_dir.join(format!("{}.webp", spec.name));
        decoded.save_with_format(&webp_path, image::ImageFormat::WebP)?;
        let kb = fs::metadata(&webp_path)?.len() / 1024;
        println!(
            "  captured {:<12} ({}x{}, {kb} KB) -> {}",
            spec.name,
            decoded.width(),
            decoded.height(),
            webp_path.display()
        );
    }

    Ok(())
}

fn build_headless_app_bin(root: &Path, profile: &str) -> Result<PathBuf, TaskError> {
    let status = Command::new("cargo")
        .current_dir(root)
        .args([
            "build",
            "--profile",
            profile,
            "-p",
            "inkling-app",
            "--bin",
            "inkling-app",
            "--no-default-features",
        ])
        .status()?;
    if !status.success() {
        return Err(TaskError::Message(format!(
            "failed to build inkling-app binary (status {status})"
        )));
    }
    let target_dir =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    let profile_dir = if profile == "dev" { "debug" } else { profile };
    let exe_name = if cfg!(windows) {
        "inkling-app.exe"
    } else {
        "inkling-app"
    };
    Ok(target_dir.join(profile_dir).join(exe_name))
}
