//! Prebuilt Cloudflare Workers Static Assets deployment and GitHub PR preview commenting for the marketing site.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::Command;

use reqwest::blocking::Client;
use serde_json::{Value, json};

use crate::{DeployTarget, TaskError};

const DOMAIN: &str = "getinkling.dev";
const PREVIEW_MARKER: &str = "<!-- inkling-site-preview -->";
const WRANGLER_CLI_PKG: &str = "wrangler@4.177.0";
const WRANGLER_CONFIG: &str = "apps/site/wrangler.jsonc";

pub(crate) fn run(root: &Path, target: DeployTarget) -> Result<(), TaskError> {
    let dist_client = root.join("apps/site/dist/client");
    if !dist_client.join("index.html").is_file() {
        return Err(TaskError::Message(format!(
            "prebuilt site output missing at {}; run `bun run build:site` first",
            dist_client.display()
        )));
    }

    match target {
        DeployTarget::Production => {
            deploy_production(root)?;
            append_summary(&format!(
                "### Marketing site production\n\nhttps://{DOMAIN}"
            ))
        }
        DeployTarget::Preview => {
            let sha = require_env("PR_HEAD_SHA")?;
            let pr_number: u64 = require_env("PR_NUMBER")?
                .parse()
                .map_err(|_| TaskError::Message("PR_NUMBER must be an integer".to_owned()))?;
            let url = deploy_preview(root, pr_number)?;
            let run_url = format!(
                "{}/{}/actions/runs/{}",
                require_env("GITHUB_SERVER_URL")?,
                require_env("GITHUB_REPOSITORY")?,
                require_env("GITHUB_RUN_ID")?,
            );
            append_summary(&format!("### Marketing site preview\n\n{url}"))?;
            let body = format!(
                "### Marketing site preview\n\n[Open preview]({url}) for commit `{sha}`.\n\n[Build details]({run_url})"
            );
            upsert_pr_comment(pr_number, PREVIEW_MARKER, &body)
        }
    }
}

/// Extracts the single `https://*.workers.dev` preview URL emitted by `wrangler versions upload`.
pub(crate) fn extract_preview_url(output: &str) -> Result<String, TaskError> {
    let mut urls: Vec<String> = Vec::new();
    for line in output.lines() {
        for token in line.split_whitespace() {
            let trimmed = token.trim_matches(|c: char| matches!(c, '(' | ')' | ',' | '.' | '`'));
            if let Some(rest) = trimmed.strip_prefix("https://")
                && let Some(host) = rest.split('/').next()
                && host.ends_with(".workers.dev")
                && host.len() > ".workers.dev".len()
                && host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
                && !urls.iter().any(|existing| existing == trimmed)
            {
                urls.push(trimmed.to_owned());
            }
        }
    }
    if let Some(alias_url) = urls.iter().find(|u| u.contains("pr-")) {
        return Ok(alias_url.clone());
    }
    if urls.len() == 1 {
        return Ok(urls.remove(0));
    }
    Err(TaskError::Message(format!(
        "Expected a Cloudflare Workers preview URL from wrangler, got {}.",
        urls.len()
    )))
}

fn deploy_production(root: &Path) -> Result<(), TaskError> {
    let _token = require_env("CLOUDFLARE_API_TOKEN")?;
    let _account_id = require_env("CLOUDFLARE_ACCOUNT_ID")?;

    let output = Command::new("bunx")
        .current_dir(root)
        .env("WRANGLER_HIDE_BANNER", "true")
        .args([WRANGLER_CLI_PKG, "deploy", "--config", WRANGLER_CONFIG])
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    print!("{stdout}");
    if !stderr.is_empty() {
        eprint!("{stderr}");
    }
    if !output.status.success() {
        return Err(TaskError::Message(format!(
            "wrangler deploy exited with status {}",
            output.status
        )));
    }
    Ok(())
}

fn deploy_preview(root: &Path, pr_number: u64) -> Result<String, TaskError> {
    let _token = require_env("CLOUDFLARE_API_TOKEN")?;
    let _account_id = require_env("CLOUDFLARE_ACCOUNT_ID")?;

    let alias = format!("pr-{pr_number}");
    let output = Command::new("bunx")
        .current_dir(root)
        .env("WRANGLER_HIDE_BANNER", "true")
        .args([
            WRANGLER_CLI_PKG,
            "versions",
            "upload",
            "--config",
            WRANGLER_CONFIG,
            "--preview-alias",
            &alias,
        ])
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    print!("{stdout}");
    if !stderr.is_empty() {
        eprint!("{stderr}");
    }
    if !output.status.success() {
        return Err(TaskError::Message(format!(
            "wrangler versions upload exited with status {}",
            output.status
        )));
    }
    extract_preview_url(&format!("{stdout}\n{stderr}"))
}

fn upsert_pr_comment(pr: u64, marker: &str, body: &str) -> Result<(), TaskError> {
    let token = require_env("GH_TOKEN")?;
    let repo = require_env("GH_REPO")?;
    let client = Client::builder().user_agent("inkling-xtask").build()?;
    let api_base = format!("https://api.github.com/repos/{repo}");

    let comments: Vec<Value> = client
        .get(format!("{api_base}/issues/{pr}/comments?per_page=100"))
        .bearer_auth(&token)
        .header("Accept", "application/vnd.github+json")
        .send()?
        .error_for_status()?
        .json()?;

    let existing_id = comments.iter().find_map(|c| {
        let matches = c
            .get("body")
            .and_then(Value::as_str)
            .is_some_and(|text| text.contains(marker));
        matches
            .then(|| c.get("id").and_then(Value::as_u64))
            .flatten()
    });

    let payload = json!({ "body": format!("{marker}\n{body}") });
    if let Some(comment_id) = existing_id {
        client
            .patch(format!("{api_base}/issues/comments/{comment_id}"))
            .bearer_auth(&token)
            .header("Accept", "application/vnd.github+json")
            .json(&payload)
            .send()?
            .error_for_status()?;
    } else {
        client
            .post(format!("{api_base}/issues/{pr}/comments"))
            .bearer_auth(&token)
            .header("Accept", "application/vnd.github+json")
            .json(&payload)
            .send()?
            .error_for_status()?;
    }
    Ok(())
}

fn require_env(name: &str) -> Result<String, TaskError> {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| TaskError::Message(format!("{name} is not set.")))
}

fn append_summary(markdown: &str) -> Result<(), TaskError> {
    if let Ok(path) = std::env::var("GITHUB_STEP_SUMMARY") {
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        writeln!(f, "{markdown}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_cloudflare_workers_preview_url() {
        let out = "\
Worker Version ID: 12345678-1234-1234-1234-1234567890ab
Version Preview URL: https://12345678-inkling-site.d5c.workers.dev
Version Preview Alias URL: https://pr-42-inkling-site.d5c.workers.dev
";
        assert_eq!(
            extract_preview_url(out).expect("preview url"),
            "https://pr-42-inkling-site.d5c.workers.dev"
        );
        assert!(extract_preview_url("no preview url here").is_err());
    }

    #[test]
    fn extracts_single_workers_dev_url_without_alias() {
        let out = "Version Preview URL: https://abc123-inkling-site.d5c.workers.dev\n";
        assert_eq!(
            extract_preview_url(out).expect("preview url"),
            "https://abc123-inkling-site.d5c.workers.dev"
        );
    }
}
