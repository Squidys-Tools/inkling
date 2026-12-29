//! CLI entry point for building Inkling's static marketing site (`getinkling.dev`).

#![forbid(unsafe_code)]

use std::path::PathBuf;

use clap::Parser;
use inkling_site::{SiteBuildOptions, default_media_dir, generate_site};

#[derive(Debug, Parser)]
#[command(
    name = "inkling-site",
    version,
    about = "Builds the getinkling.dev static site in pure Rust"
)]
struct Args {
    /// Output directory for static HTML/CSS/JS/media files.
    #[arg(long, default_value = "dist/site")]
    out: PathBuf,

    /// Workspace root containing `Cargo.lock` for real SPDX BOM generation.
    #[arg(long, default_value = ".")]
    workspace: PathBuf,

    /// Optional static media directory to copy into `<out>/media`.
    #[arg(long)]
    media: Option<PathBuf>,
}

fn main() {
    let args = Args::parse();
    let media_dir = args
        .media
        .or_else(|| Some(default_media_dir(&args.workspace)));

    match generate_site(&SiteBuildOptions {
        out_dir: args.out.clone(),
        workspace_root: args.workspace,
        media_dir,
    }) {
        Ok(report) => {
            println!(
                "Built {} pages -> {} (css={}, js={}, bom={} crates)",
                report.pages_written,
                args.out.display(),
                report.css_href,
                report.js_href,
                report.bom_components
            );
        }
        Err(err) => {
            eprintln!("inkling-site build failed: {err}");
            std::process::exit(1);
        }
    }
}
