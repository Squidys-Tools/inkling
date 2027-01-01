//! Centralized workspace automation, packaging, release management, version management,
//! WASM builds, Cloudflare Workers marketing site deployment, and native Linux screenshots.

#![forbid(unsafe_code)]

mod package;
mod release;
mod site_deploy;
mod site_shots;
mod version;
mod wasm;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};

#[derive(Debug, Parser)]
#[command(name = "inkling-xtask", about = "Inkling workspace automation CLI")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Check, sync, or bump the unified repository VERSION across all manifests.
    Version {
        /// Verify every manifest matches root VERSION.
        #[arg(long, conflicts_with_all = ["sync", "bump"])]
        check: bool,
        /// Align every manifest with root VERSION.
        #[arg(long, conflicts_with_all = ["check", "bump"])]
        sync: bool,
        /// Increment root VERSION and sync all manifests.
        #[arg(long, value_enum)]
        bump: Option<BumpKind>,
        /// Explicit semver version when `--bump custom` is used.
        #[arg(long)]
        custom_version: Option<String>,
    },
    /// Rebuild all Inkling Rust/WASM crates and copy artifacts to packages/inkling-wasm/wasm/.
    BuildWasm,
    /// Build and bundle native Rune desktop packages for Linux, macOS, or Windows.
    Package {
        /// Target operating system package layout.
        #[arg(value_enum)]
        platform: PackagePlatform,
        /// Output directory (defaults to dist/packages/<platform>).
        #[arg(long, env = "OUT_DIR")]
        out_dir: Option<PathBuf>,
    },
    /// Release planning, GitHub Release asset sync, metadata generation, and Homebrew updates.
    Release {
        #[command(subcommand)]
        action: release::ReleaseCommand,
    },
    /// Deploy the prebuilt marketing site to Cloudflare Workers (preview or production).
    SiteDeploy {
        /// Deployment target environment.
        #[arg(value_enum)]
        target: DeployTarget,
    },
    /// Capture fresh native Linux Anomaly Rune screenshots into assets/screenshots/.
    SiteShots {
        /// Path to a prebuilt `inkling-app` binary (built automatically if omitted).
        #[arg(long)]
        app_bin: Option<PathBuf>,
        /// Output directory for WebP screenshots (defaults to assets/screenshots).
        #[arg(long)]
        out_dir: Option<PathBuf>,
        /// Cargo profile to use if building `inkling-app` automatically (default: ci).
        #[arg(long, default_value = "ci")]
        profile: String,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum BumpKind {
    Patch,
    Minor,
    Major,
    Custom,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum PackagePlatform {
    Linux,
    Macos,
    Windows,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum DeployTarget {
    Preview,
    Production,
    Cleanup,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum TaskError {
    #[error("{0}")]
    Message(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Image error: {0}")]
    Image(#[from] image::ImageError),
    #[error("Zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
}

pub(crate) fn workspace_root() -> Result<PathBuf, TaskError> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .ok_or_else(|| TaskError::Message("could not locate workspace root".to_owned()))
}

fn run(cli: Cli) -> Result<(), TaskError> {
    let root = workspace_root()?;
    match cli.command {
        Command::Version {
            check,
            sync,
            bump,
            custom_version,
        } => {
            if let Some(kind) = bump {
                version::bump_and_sync(&root, kind, custom_version.as_deref())
            } else if sync {
                version::run_sync(&root)
            } else {
                let _ = check;
                version::run_check(&root)
            }
        }
        Command::BuildWasm => wasm::build_all(&root),
        Command::Package { platform, out_dir } => {
            package::build_packages(&root, platform, out_dir.as_deref())
        }
        Command::Release { action } => release::run(&root, action),
        Command::SiteDeploy { target } => site_deploy::run(&root, target),
        Command::SiteShots {
            app_bin,
            out_dir,
            profile,
        } => site_shots::capture_all(&root, app_bin.as_deref(), out_dir.as_deref(), &profile),
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
