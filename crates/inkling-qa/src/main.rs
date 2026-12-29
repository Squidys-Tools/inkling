//! Pure-Rust CLI for `inkling-qa`: run full E2E suites, capture & pixel-audit headless PNG
//! matrices with HTML/Markdown visual dossiers, diff before/after renders, or serve `rmcp` MCP.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use inkling_qa::mcp::InklingQaMcp;
use inkling_qa::{
    QaDriver, SnapOptions, SnapshotEntry, audit_png_file, diff_png_files, run_full_suite,
    write_dossier,
};
use inkling_rune_kit::InklingThemeMode;
use rmcp::ServiceExt;

#[derive(Debug, Parser)]
#[command(
    name = "inkling-qa",
    about = "Pure-Rust Agent QA Framework for Inkling"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Run all human-like E2E and adversarial QA scenarios (Runtime + SQLite + a11y + overlap audits).
    Run {
        /// Optional directory to write `report.md` and `report.html`.
        #[arg(long)]
        dossier_dir: Option<PathBuf>,
    },
    /// Render and pixel-audit headless PNG screenshots of Inkling scenes + generate visual dossier.
    Snap {
        /// Path to the compiled `inkling-app` binary.
        #[arg(long)]
        app_bin: PathBuf,
        /// Output directory for rendered PNGs, tree JSON, `report.md`, and `report.html`.
        #[arg(long)]
        out_dir: PathBuf,
        /// Optional comma-separated list of scenes (defaults to core visual matrix).
        #[arg(long)]
        scenes: Option<String>,
        /// Viewport width in logical points.
        #[arg(long, default_value_t = 1440)]
        width: u32,
        /// Viewport height in logical points.
        #[arg(long, default_value_t = 900)]
        height: u32,
    },
    /// Compare two rendered PNG screenshots and print perceptual RMSE + changed-pixel percentage.
    Diff {
        /// Path to baseline PNG.
        before: PathBuf,
        /// Path to updated PNG.
        after: PathBuf,
    },
    /// Start the interactive pure-Rust `rmcp` MCP server over stdio.
    Mcp {
        /// Path to the compiled `inkling-app` binary for `--snap` tool calls.
        #[arg(long)]
        app_bin: PathBuf,
    },
}

const DEFAULT_SNAP_SCENES: &[&str] = &[
    "demo",
    "light",
    "high-contrast-dark",
    "detail-article",
    "detail-note",
    "shuffle",
    "capture",
    "settings-appearance",
    "settings-bom",
    "about",
    "shortcuts",
    "onboarding",
];

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Commands::Run { dossier_dir } => run_suite_cmd(dossier_dir).await,
        Commands::Snap {
            app_bin,
            out_dir,
            scenes,
            width,
            height,
        } => snap_matrix_cmd(&app_bin, &out_dir, scenes.as_deref(), width, height).await,
        Commands::Diff { before, after } => diff_cmd(&before, &after),
        Commands::Mcp { app_bin } => {
            let service = InklingQaMcp::new(app_bin);
            let transport = rmcp::transport::stdio();
            match service.serve(transport).await {
                Ok(running) => {
                    let _ = running.waiting().await;
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("inkling-qa mcp failed: {err}");
                    ExitCode::FAILURE
                }
            }
        }
    }
}

async fn run_suite_cmd(dossier_dir: Option<PathBuf>) -> ExitCode {
    match run_full_suite().await {
        Ok(report) => {
            if let Some(dir) = dossier_dir
                && let Err(err) = write_dossier(&dir, &report, &[])
            {
                eprintln!("failed to write dossier: {err}");
                return ExitCode::FAILURE;
            }
            println!(
                "{}",
                serde_json::to_string_pretty(&report).unwrap_or_default()
            );
            if report.all_passed() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(err) => {
            eprintln!("inkling-qa run failed: {err}");
            ExitCode::FAILURE
        }
    }
}

async fn snap_matrix_cmd(
    app_bin: &std::path::Path,
    out_dir: &std::path::Path,
    scenes: Option<&str>,
    width: u32,
    height: u32,
) -> ExitCode {
    let scene_list: Vec<String> = scenes.map_or_else(
        || DEFAULT_SNAP_SCENES.iter().map(|&s| s.to_owned()).collect(),
        |s| s.split(',').map(|x| x.trim().to_owned()).collect(),
    );
    let mut failed = 0_usize;
    let mut entries = Vec::new();
    for scene in scene_list {
        let theme = if scene == "light" || scene == "high-contrast-light" {
            InklingThemeMode::Light
        } else {
            InklingThemeMode::Dark
        };
        let file_name = format!("{scene}.png");
        let png = out_dir.join(&file_name);
        let tree = out_dir.join(format!("{scene}.tree.json"));
        let opts = SnapOptions {
            scene: scene.clone(),
            theme,
            width,
            height,
            scale: 2,
            settle: true,
        };
        match QaDriver::capture_headless_png(app_bin, &opts, &png, Some(&tree))
            .map_err(|e| e.to_string())
            .and_then(|p| audit_png_file(&p, theme.is_dark()))
        {
            Ok(audit) => {
                println!(
                    "OK   {scene:<22} {}x{} mean_luma={:.3} stddev={:.3} buckets={}",
                    audit.width,
                    audit.height,
                    audit.mean_luma,
                    audit.luma_stddev,
                    audit.distinct_rgb_buckets
                );
                entries.push(SnapshotEntry {
                    scene,
                    file_name,
                    theme: theme.label().to_owned(),
                    audit,
                });
            }
            Err(err) => {
                eprintln!("FAIL {scene:<22} {err}");
                failed += 1;
            }
        }
    }
    if let Ok(suite) = run_full_suite().await {
        if let Err(err) = write_dossier(out_dir, &suite, &entries) {
            eprintln!("failed to write visual QA dossier: {err}");
            failed += 1;
        }
        if !suite.all_passed() {
            eprintln!("E2E QA suite reported {} failure(s)", suite.failed);
            failed += suite.failed;
        }
    }
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn diff_cmd(before: &std::path::Path, after: &std::path::Path) -> ExitCode {
    match diff_png_files(before, after) {
        Ok(diff) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&diff).unwrap_or_default()
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("inkling-qa diff failed: {err}");
            ExitCode::FAILURE
        }
    }
}
