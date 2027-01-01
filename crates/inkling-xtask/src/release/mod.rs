//! Centralized release planning, changelog generation, GitHub Release sync, and Homebrew automation.

mod changelog;
mod github;
mod homebrew;
mod plan;

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::Utc;
use clap::{Subcommand, ValueEnum};

use crate::TaskError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum ReleaseChannel {
    Stable,
    Nightly,
}

impl ReleaseChannel {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Nightly => "nightly",
        }
    }
}

#[derive(Debug, clap::Args)]
pub(crate) struct PlanArgs {
    #[arg(long)]
    event_name: String,
    #[arg(long)]
    ref_name: String,
    #[arg(long)]
    ref_type: String,
    #[arg(long)]
    sha: String,
    #[arg(long)]
    run_number: String,
    #[arg(long, default_value = "")]
    mode: String,
    #[arg(long, default_value = "current")]
    bump: String,
    #[arg(long, default_value = "")]
    custom_version: String,
    #[arg(long, default_value = "minor")]
    next_main_bump: String,
    #[arg(long)]
    version_file: Option<PathBuf>,
}

#[derive(Debug, clap::Args)]
struct SyncVisibilityArgs {
    #[arg(long, default_value_t = false, action = clap::ArgAction::Set)]
    prerelease: bool,
    #[arg(long, default_value_t = false, action = clap::ArgAction::Set)]
    make_latest: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct SyncArgs {
    #[arg(long)]
    repo: String,
    #[arg(long)]
    tag: String,
    #[arg(long)]
    target_sha: String,
    #[arg(long)]
    name: String,
    #[arg(long)]
    assets_dir: PathBuf,
    #[command(flatten)]
    visibility: SyncVisibilityArgs,
    #[arg(long)]
    body: Option<String>,
    #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
    generate_notes: bool,
    #[arg(long, default_value_t = false, action = clap::ArgAction::Set)]
    update_tag_ref: bool,
    #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
    prune_stale: bool,
}

#[derive(Debug, Subcommand)]
pub(crate) enum ReleaseCommand {
    /// Resolve version, channel, release branch, and main-advance plan from CI context.
    Plan(PlanArgs),
    /// Generate SHA256SUMS.txt, manifest.json, and channel promotion flags.
    Metadata {
        #[arg(long)]
        assets_dir: PathBuf,
        #[arg(long)]
        repo: String,
        #[arg(long)]
        build_version: String,
        #[arg(long)]
        tag: String,
        #[arg(long, value_enum)]
        channel: ReleaseChannel,
        #[arg(long, default_value_t = false, action = clap::ArgAction::Set)]
        prerelease: bool,
    },
    /// Create/update a GitHub Release, replace assets with verified retries, and prune stale files.
    Sync(SyncArgs),
    /// Ensure a `## <version>` section exists in `CHANGELOG.md` from git commits since the previous stable tag.
    Changelog {
        #[arg(long)]
        version: String,
    },
    /// Merge a `## <version>` section from another `CHANGELOG.md` into the root `CHANGELOG.md` in `SemVer` order.
    ChangelogMerge {
        #[arg(long)]
        source: PathBuf,
        #[arg(long)]
        version: String,
    },
    /// Render Homebrew casks and CLI formula in a cloned getinkling/homebrew-tap repo.
    Homebrew {
        #[arg(long)]
        manifest: PathBuf,
        #[arg(long)]
        tap_dir: PathBuf,
        #[arg(long)]
        base_version: String,
        #[arg(long, default_value_t = false, action = clap::ArgAction::Set)]
        update_stable: bool,
        #[arg(long, default_value_t = false, action = clap::ArgAction::Set)]
        update_nightly: bool,
    },
}

pub(crate) fn run(root: &Path, action: ReleaseCommand) -> Result<(), TaskError> {
    match action {
        ReleaseCommand::Plan(args) => run_plan(root, &args),
        ReleaseCommand::Metadata {
            assets_dir,
            repo,
            build_version,
            tag,
            channel,
            prerelease,
        } => run_metadata(
            root,
            &assets_dir,
            &repo,
            &build_version,
            &tag,
            channel,
            prerelease,
        ),
        ReleaseCommand::Sync(args) => run_sync(args),
        ReleaseCommand::Changelog { version } => {
            let tags = git_tags(root)?;
            if changelog::ensure_changelog_entry(root, &version, &tags)? {
                println!("Added CHANGELOG.md entry for {version}");
            } else {
                println!("CHANGELOG.md already up to date for {version}");
            }
            Ok(())
        }
        ReleaseCommand::ChangelogMerge { source, version } => {
            if changelog::merge_changelog_section(root, &source, &version)? {
                println!("Merged CHANGELOG.md section for {version}");
            } else {
                println!("CHANGELOG.md already contains {version}");
            }
            Ok(())
        }
        ReleaseCommand::Homebrew {
            manifest,
            tap_dir,
            base_version,
            update_stable,
            update_nightly,
        } => {
            let written = homebrew::update_homebrew_tap(
                &manifest,
                &tap_dir,
                &base_version,
                update_stable,
                update_nightly,
            )?;
            for path in written {
                println!("Updated {}", path.display());
            }
            Ok(())
        }
    }
}

fn run_plan(root: &Path, args: &PlanArgs) -> Result<(), TaskError> {
    let ver_path = args
        .version_file
        .clone()
        .unwrap_or_else(|| root.join("VERSION"));
    let current_version = fs::read_to_string(&ver_path)?.trim().to_owned();
    let tags = git_tags(root)?;
    let head_tags = git_tags_pointing_at_head(root)?;
    let today = Utc::now().format("%Y%m%d").to_string();
    let result = plan::resolve_plan(&plan::PlanInput {
        event_name: &args.event_name,
        ref_name: &args.ref_name,
        ref_type: &args.ref_type,
        sha: &args.sha,
        current_version: &current_version,
        existing_tags: &tags,
        head_tags: &head_tags,
        run_number: &args.run_number,
        mode: &args.mode,
        bump: &args.bump,
        custom_version: &args.custom_version,
        next_main_bump: &args.next_main_bump,
        today: &today,
    })?;
    write_github_outputs(&result.github_outputs())?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

fn run_sync(args: SyncArgs) -> Result<(), TaskError> {
    let client = github::GitHubHttpClient::new(github_token_from_env()?)?;
    let notes = match args.body {
        Some(text) => github::ReleaseNotes::Explicit(text),
        None if args.generate_notes => github::ReleaseNotes::AutoGenerated,
        None => github::ReleaseNotes::Preserve,
    };
    let _ = github::sync_github_release(
        &client,
        &github::SyncReleaseOptions {
            repo: &args.repo,
            tag: &args.tag,
            target_sha: &args.target_sha,
            name: &args.name,
            assets_dir: &args.assets_dir,
            release_kind: github::ReleaseVisibility {
                prerelease: args.visibility.prerelease,
                make_latest: args.visibility.make_latest,
            },
            notes,
            update_tag_ref: args.update_tag_ref,
            prune_stale: args.prune_stale,
        },
    )?;
    Ok(())
}

fn run_metadata(
    root: &Path,
    assets_dir: &Path,
    repo: &str,
    build_version: &str,
    tag: &str,
    channel: ReleaseChannel,
    prerelease: bool,
) -> Result<(), TaskError> {
    let manifest =
        github::generate_metadata_files(assets_dir, repo, build_version, tag, channel, None)?;
    let current_nightly = if channel == ReleaseChannel::Stable {
        github_token_from_env()
            .ok()
            .and_then(|token| github::GitHubHttpClient::new(token).ok())
            .and_then(|client| client.fetch_release_manifest_version(repo, "nightly"))
    } else {
        None
    };
    let flags = plan::compute_promotion_flags(
        channel,
        build_version,
        prerelease,
        &git_tags(root)?,
        current_nightly.as_deref(),
    )?;

    let pretty_date = Utc::now().format("%Y-%m-%d").to_string();
    let (release_name, rolling_name) = match channel {
        ReleaseChannel::Nightly => (
            format!("Inkling {build_version}"),
            format!("Inkling Nightly ({build_version} · {pretty_date})"),
        ),
        ReleaseChannel::Stable => (
            format!("Inkling {tag}"),
            format!("Inkling {tag} (Nightly channel)"),
        ),
    };
    write_github_outputs(&[
        ("release_name", release_name.clone()),
        ("rolling_name", rolling_name.clone()),
        ("is_latest_stable", bool_str(flags.is_latest_stable)),
        (
            "update_rolling_nightly",
            bool_str(flags.update_rolling_nightly),
        ),
        ("update_homebrew_stable", bool_str(flags.is_latest_stable)),
        (
            "update_homebrew_nightly",
            bool_str(flags.update_rolling_nightly),
        ),
    ])?;
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "manifest_version": manifest.version,
            "release_name": release_name,
            "rolling_name": rolling_name,
            "flags": flags,
        }))?
    );
    Ok(())
}

pub(crate) fn bool_str(value: bool) -> String {
    if value { "true" } else { "false" }.to_owned()
}

fn github_token_from_env() -> Result<String, TaskError> {
    std::env::var("GH_TOKEN")
        .or_else(|_| std::env::var("GITHUB_TOKEN"))
        .ok()
        .filter(|t| !t.trim().is_empty())
        .ok_or_else(|| TaskError::Message("GH_TOKEN or GITHUB_TOKEN is required".to_owned()))
}

fn git_tags(root: &Path) -> Result<std::collections::HashSet<String>, TaskError> {
    git_tag_query(root, &["tag", "-l"])
}

fn git_tags_pointing_at_head(root: &Path) -> Result<std::collections::HashSet<String>, TaskError> {
    git_tag_query(root, &["tag", "--points-at", "HEAD"])
}

fn git_tag_query(
    root: &Path,
    args: &[&str],
) -> Result<std::collections::HashSet<String>, TaskError> {
    let output = Command::new("git").current_dir(root).args(args).output()?;
    if !output.status.success() {
        return Err(TaskError::Message(format!(
            "git {} failed with {}",
            args.join(" "),
            output.status
        )));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToOwned::to_owned)
        .collect())
}

fn write_github_outputs(pairs: &[(&str, String)]) -> Result<(), TaskError> {
    let Ok(path) = std::env::var("GITHUB_OUTPUT") else {
        return Ok(());
    };
    if path.is_empty() {
        return Ok(());
    }
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    for (key, value) in pairs {
        if value.contains('\n') {
            return Err(TaskError::Message(format!(
                "multiline GITHUB_OUTPUT value not supported for {key}"
            )));
        }
        writeln!(file, "{key}={value}")?;
    }
    Ok(())
}
