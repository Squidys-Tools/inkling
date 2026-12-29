//! Prebuilt Vercel deployment and GitHub PR preview commenting for the marketing site.
//!
//! Replaces `tools/ci/site-deploy.ts` and `tools/ci/github.ts`.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use reqwest::blocking::Client;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{DeployTarget, TaskError};

const DOMAIN: &str = "getinkling.dev";
const VERCEL_API: &str = "https://api.vercel.com";
const PREVIEW_MARKER: &str = "<!-- inkling-site-preview -->";
const VERCEL_CLI_PKG: &str = "vercel@65.9.0";

#[derive(Debug, Default, Deserialize)]
struct SiteVercelJson {
    #[serde(default)]
    rewrites: Vec<RewriteRule>,
    #[serde(default)]
    redirects: Vec<RedirectRule>,
}

#[derive(Debug, Deserialize)]
struct RewriteRule {
    source: String,
    destination: String,
}

#[derive(Debug, Deserialize)]
struct RedirectRule {
    source: String,
    destination: String,
    permanent: Option<bool>,
}

pub(crate) fn run(root: &Path, target: DeployTarget) -> Result<(), TaskError> {
    match target {
        DeployTarget::Production => {
            let sha = require_env("GITHUB_SHA")?;
            let url = deploy(root, true, &sha)?;
            promote(&url, DOMAIN)
        }
        DeployTarget::Preview => {
            let sha = require_env("PR_HEAD_SHA")?;
            let url = deploy(root, false, &sha)?;
            let run_url = format!(
                "{}/{}/actions/runs/{}",
                require_env("GITHUB_SERVER_URL")?,
                require_env("GITHUB_REPOSITORY")?,
                require_env("GITHUB_RUN_ID")?,
            );
            append_summary(&format!("### Marketing site preview\n\n{url}"))?;
            let pr_number: u64 = require_env("PR_NUMBER")?
                .parse()
                .map_err(|_| TaskError::Message("PR_NUMBER must be an integer".to_owned()))?;
            let body = format!(
                "### Marketing site preview\n\n[Open preview]({url}) for commit `{sha}`.\n\n[Build details]({run_url})"
            );
            upsert_pr_comment(pr_number, PREVIEW_MARKER, &body)
        }
    }
}

/// Extracts the single `https://*.vercel.app` URL from Vercel CLI stdout.
pub(crate) fn extract_deployment_url(output: &str) -> Result<String, TaskError> {
    let urls: Vec<&str> = output
        .lines()
        .map(str::trim)
        .filter(|line| {
            line.strip_prefix("https://")
                .and_then(|rest| rest.strip_suffix(".vercel.app"))
                .is_some_and(|host| {
                    !host.is_empty()
                        && host
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
                })
        })
        .collect();
    if urls.len() != 1 {
        return Err(TaskError::Message(format!(
            "Expected one deployment URL from Vercel, got {}.",
            urls.len()
        )));
    }
    Ok(urls[0].to_owned())
}

/// Stages `apps/site/dist/client` into Vercel Build Output API v3 (`.vercel/output`).
pub(crate) fn prepare_prebuilt_site(
    root: &Path,
    org_id: &str,
    project_id: &str,
) -> Result<(), TaskError> {
    let site_dir = root.join("apps/site");
    let dist_client = site_dir.join("dist/client");
    let vercel_dir = root.join(".vercel");
    let output_dir = vercel_dir.join("output");
    let static_dir = output_dir.join("static");

    let site_config: SiteVercelJson =
        serde_json::from_str(&fs::read_to_string(site_dir.join("vercel.json"))?)?;

    if output_dir.exists() {
        fs::remove_dir_all(&output_dir)?;
    }
    fs::create_dir_all(&static_dir)?;
    copy_dir_recursive(&dist_client, &static_dir)?;

    fs::write(
        vercel_dir.join("project.json"),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&json!({
                "projectId": project_id,
                "orgId": org_id,
            }))?
        ),
    )?;

    let mut routes: Vec<Value> = Vec::new();
    for r in &site_config.redirects {
        let status = if r.permanent == Some(false) { 307 } else { 308 };
        routes.push(json!({
            "src": format!("^{}$", r.source),
            "status": status,
            "headers": { "Location": r.destination },
        }));
    }

    routes.push(json!({
        "src": "^/assets/([^/]+-[A-Za-z0-9_-]{8}\\.[a-z0-9]+)$",
        "headers": { "Cache-Control": "public, max-age=31536000, immutable" },
        "continue": true,
    }));
    routes.push(json!({
        "src": "^/demo/assets/([^/]+-[A-Za-z0-9_-]{8}\\.[a-z0-9]+)$",
        "headers": { "Cache-Control": "public, max-age=31536000, immutable" },
        "continue": true,
    }));

    for r in &site_config.rewrites {
        routes.push(json!({
            "src": format!("^{}$", r.source),
            "dest": r.destination,
        }));
    }

    routes.push(json!({ "handle": "filesystem" }));
    routes.push(json!({ "src": "^/(.+)/$", "dest": "/$1/index.html" }));
    routes.push(json!({ "src": "^/(.*)", "status": 404, "dest": "/404.html" }));

    fs::write(
        output_dir.join("config.json"),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&json!({
                "version": 3,
                "routes": routes,
            }))?
        ),
    )?;
    Ok(())
}

fn deploy(root: &Path, production: bool, sha: &str) -> Result<String, TaskError> {
    let org_id = require_env("VERCEL_ORG_ID")?;
    let project_id = require_env("VERCEL_PROJECT_ID")?;
    let token = require_env("VERCEL_TOKEN")?;

    prepare_prebuilt_site(root, &org_id, &project_id)?;

    let mut cmd = Command::new("bunx");
    cmd.current_dir(root).args([
        VERCEL_CLI_PKG,
        "deploy",
        "--prebuilt",
        "--archive=tgz",
        "--yes",
        "--token",
        &token,
    ]);
    if production {
        cmd.args(["--prod", "--skip-domain"]);
    }
    cmd.args(["--meta", &format!("githubSha={sha}")]);

    let output = cmd.output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    print!("{stdout}");
    if !stderr.is_empty() {
        eprint!("{stderr}");
    }
    if !output.status.success() {
        return Err(TaskError::Message(format!(
            "vercel deploy exited with status {}",
            output.status
        )));
    }
    extract_deployment_url(&stdout)
}

fn vercel_api(client: &Client, method: &reqwest::Method, path: &str) -> Result<Value, TaskError> {
    let org_id = require_env("VERCEL_ORG_ID")?;
    let token = require_env("VERCEL_TOKEN")?;
    let sep = if path.contains('?') { '&' } else { '?' };
    let url = format!("{VERCEL_API}{path}{sep}teamId={org_id}");
    let resp = client
        .request(method.clone(), &url)
        .bearer_auth(&token)
        .send()?;
    let status = resp.status();
    let body = resp.text()?;
    if !status.is_success() {
        return Err(TaskError::Message(format!(
            "{method} {path}: {status} {body}"
        )));
    }
    if body.is_empty() {
        Ok(Value::Null)
    } else {
        Ok(serde_json::from_str(&body)?)
    }
}

fn promote(url: &str, domain: &str) -> Result<(), TaskError> {
    let client = Client::builder().user_agent("inkling-xtask").build()?;
    let host = url
        .strip_prefix("https://")
        .and_then(|s| s.split('/').next())
        .ok_or_else(|| TaskError::Message(format!("invalid deployment URL: {url}")))?;
    let info = vercel_api(
        &client,
        &reqwest::Method::GET,
        &format!("/v13/deployments/{host}"),
    )?;
    let id = info
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| TaskError::Message("Vercel response missing deployment id".to_owned()))?;
    let project_id = require_env("VERCEL_PROJECT_ID")?;
    vercel_api(
        &client,
        &reqwest::Method::POST,
        &format!("/v10/projects/{project_id}/promote/{id}"),
    )?;

    for _ in 0..30 {
        let alias = vercel_api(
            &client,
            &reqwest::Method::GET,
            &format!("/v4/aliases/{domain}"),
        )?;
        if alias.get("deploymentId").and_then(Value::as_str) == Some(id) {
            return append_summary(&format!("{domain} serves {url}"));
        }
        std::thread::sleep(Duration::from_secs(10));
    }
    Err(TaskError::Message(format!(
        "{domain} still does not point at {id}."
    )))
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

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), TaskError> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            fs::copy(&from, &to)?;
        }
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
    fn extracts_single_vercel_url() {
        let out = "Vercel CLI 65.9.0\nInspect: https://vercel.com/team/proj\nhttps://inkling-abc123.vercel.app\n";
        assert_eq!(
            extract_deployment_url(out).expect("url"),
            "https://inkling-abc123.vercel.app"
        );
        assert!(extract_deployment_url("no url here").is_err());
    }

    #[test]
    fn prepares_prebuilt_vercel_output() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("apps/site/dist/client/assets")).expect("mkdir");
        fs::write(
            dir.path().join("apps/site/dist/client/index.html"),
            "<!doctype html><html></html>",
        )
        .expect("write index");
        fs::write(
            dir.path().join("apps/site/vercel.json"),
            r#"{"redirects":[{"source":"/privacy","destination":"/legal/privacy","permanent":true}]}"#,
        )
        .expect("write vercel.json");

        prepare_prebuilt_site(dir.path(), "org_1", "prj_1").expect("prepare");
        assert!(
            dir.path()
                .join(".vercel/output/static/index.html")
                .is_file()
        );
        let cfg: Value = serde_json::from_str(
            &fs::read_to_string(dir.path().join(".vercel/output/config.json")).expect("cfg"),
        )
        .expect("parse");
        assert_eq!(cfg["version"], 3);
    }
}
