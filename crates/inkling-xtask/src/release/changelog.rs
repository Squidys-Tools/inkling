//! Automated `CHANGELOG.md` generation compatible with `apps/site/recentHistory.ts`.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

use super::plan::SemVer;
use crate::TaskError;

const MAX_ITEMS_PER_RELEASE: usize = 25;
const INTERNAL_SCOPES: &[&str] = &["ci", "demo", "deps", "release", "site", "verify"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChangeKind {
    New,
    Fixed,
    Faster,
}

impl ChangeKind {
    const fn label(self) -> &'static str {
        match self {
            Self::New => "New",
            Self::Fixed => "Fixed",
            Self::Faster => "Faster",
        }
    }
}

/// Generates and inserts a `## <version>` section in `CHANGELOG.md` in descending `SemVer` order
/// when missing. Returns `Ok(true)` if `CHANGELOG.md` was modified.
pub(crate) fn ensure_changelog_entry(
    root: &Path,
    version: &str,
    existing_tags: &HashSet<String>,
) -> Result<bool, TaskError> {
    let ver = SemVer::parse(version)?;
    if ver.is_prerelease() {
        return Ok(false);
    }

    let changelog_path = root.join("CHANGELOG.md");
    let current = if changelog_path.is_file() {
        fs::read_to_string(&changelog_path)?
    } else {
        "# Changelog\n".to_owned()
    };

    let target_core = ver.core();
    if has_version_heading(&current, &target_core) {
        return Ok(false);
    }

    let prev_tag = previous_stable_tag(&ver, existing_tags);
    let subjects = commit_subjects_since(root, prev_tag.as_deref())?;
    let section = render_changelog_section(&target_core, &subjects);
    let updated = insert_changelog_section(&current, &ver, &section);
    fs::write(&changelog_path, updated)?;
    Ok(true)
}

/// Copies a single `## <version>` section from `source_path` into `root/CHANGELOG.md` in
/// descending `SemVer` order if not already present.
pub(crate) fn merge_changelog_section(
    root: &Path,
    source_path: &Path,
    version: &str,
) -> Result<bool, TaskError> {
    let ver = SemVer::parse(version)?;
    if ver.is_prerelease() {
        return Ok(false);
    }
    let target_core = ver.core();
    let source = fs::read_to_string(source_path)?;
    let Some(section) = extract_version_section(&source, &target_core) else {
        return Ok(false);
    };

    let changelog_path = root.join("CHANGELOG.md");
    let current = if changelog_path.is_file() {
        fs::read_to_string(&changelog_path)?
    } else {
        "# Changelog\n".to_owned()
    };
    if has_version_heading(&current, &target_core) {
        return Ok(false);
    }

    let updated = insert_changelog_section(&current, &ver, &section);
    fs::write(&changelog_path, updated)?;
    Ok(true)
}

fn has_version_heading(markdown: &str, version_core: &str) -> bool {
    let plain = format!("## {version_core}");
    let with_v = format!("## v{version_core}");
    markdown.lines().any(|line| {
        let trimmed = line.trim();
        trimmed == plain || trimmed == with_v
    })
}

fn extract_version_section(markdown: &str, version_core: &str) -> Option<String> {
    let plain = format!("## {version_core}");
    let with_v = format!("## v{version_core}");
    let mut collecting = false;
    let mut lines = Vec::new();
    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("## ") {
            if collecting {
                break;
            }
            if trimmed == plain || trimmed == with_v {
                collecting = true;
            }
        }
        if collecting {
            lines.push(line);
        }
    }
    if lines.is_empty() {
        return None;
    }
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    let mut section = lines.join("\n");
    section.push('\n');
    Some(section)
}

fn previous_stable_tag(target: &SemVer, existing_tags: &HashSet<String>) -> Option<String> {
    existing_tags
        .iter()
        .filter(|tag| tag.starts_with('v'))
        .filter_map(|tag| {
            let parsed = SemVer::parse(tag).ok()?;
            (!parsed.is_prerelease() && parsed < *target).then_some((parsed, tag.clone()))
        })
        .max_by(|(a, _), (b, _)| a.cmp(b))
        .map(|(_, tag)| tag)
}

fn commit_subjects_since(root: &Path, prev_tag: Option<&str>) -> Result<Vec<String>, TaskError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(root)
        .args(["log", "--no-merges", "--format=%s"]);
    if let Some(tag) = prev_tag {
        cmd.arg(format!("{tag}..HEAD"));
    } else {
        cmd.args(["-n", "50"]);
    }
    let output = cmd.output()?;
    if !output.status.success() {
        return Err(TaskError::Message(format!(
            "git log failed with {}",
            output.status
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToOwned::to_owned)
        .collect())
}

fn strip_pr_suffix(text: &str) -> &str {
    let trimmed = text.trim();
    if let Some(without_paren) = trimmed.strip_suffix(')')
        && let Some((prefix, pr_part)) = without_paren.rsplit_once(" (#")
        && !pr_part.is_empty()
        && pr_part.bytes().all(|b| b.is_ascii_digit())
    {
        return prefix.trim_end();
    }
    trimmed
}

fn classify_commit(subject: &str) -> Option<(ChangeKind, String)> {
    let cleaned = subject.replace("[skip ci]", "");
    let trimmed = cleaned.trim();
    let (prefix, rest) = trimmed.split_once(':')?;

    let prefix_clean = prefix.trim_end_matches('!').trim();
    let (kind_raw, scope_raw) = match prefix_clean.split_once('(') {
        Some((k, s)) => (k.trim(), Some(s.trim_end_matches(')').trim())),
        None => (prefix_clean, None),
    };
    if let Some(scope) = scope_raw {
        let scopes_internal = scope
            .split(',')
            .map(|part| part.trim().to_ascii_lowercase())
            .all(|part| INTERNAL_SCOPES.contains(&part.as_str()));
        if scopes_internal {
            return None;
        }
    }

    let kind = match kind_raw.to_ascii_lowercase().as_str() {
        "feat" => ChangeKind::New,
        "fix" => ChangeKind::Fixed,
        "perf" => ChangeKind::Faster,
        _ => return None,
    };
    let summary = strip_pr_suffix(rest);
    if summary.is_empty() {
        return None;
    }
    let mut chars = summary.chars();
    let first = chars.next()?;
    let capitalized = format!("{}{}", first.to_uppercase(), chars.as_str());
    let normalized = if capitalized.ends_with('.') {
        capitalized
    } else {
        format!("{capitalized}.")
    };
    Some((kind, normalized))
}

fn render_changelog_section(version_core: &str, subjects: &[String]) -> String {
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    for subject in subjects {
        if let Some((kind, text)) = classify_commit(subject)
            && seen.insert(text.to_ascii_lowercase())
        {
            items.push((kind, text));
            if items.len() >= MAX_ITEMS_PER_RELEASE {
                break;
            }
        }
    }
    if items.is_empty() {
        items.push((
            ChangeKind::New,
            format!("Maintenance release {version_core}."),
        ));
    }

    let mut out = format!("## {version_core}\n\n");
    for (kind, text) in items {
        let _ = writeln!(out, "- **{}**: {text}", kind.label());
    }
    out
}

fn parse_section_heading_version(line: &str) -> Option<SemVer> {
    let rest = line.trim().strip_prefix("## ")?.trim();
    SemVer::parse(rest).ok().filter(|v| !v.is_prerelease())
}

fn insert_changelog_section(existing: &str, target_ver: &SemVer, section: &str) -> String {
    let trimmed = existing.trim_start();
    let body = trimmed
        .strip_prefix("# Changelog")
        .map_or(trimmed, |rest| rest.trim_start_matches(['\r', '\n']));
    if body.is_empty() {
        return format!("# Changelog\n\n{section}");
    }

    // Split existing body into `## ...` blocks while preserving order.
    let mut blocks: Vec<(Option<SemVer>, String)> = Vec::new();
    let mut cur_ver: Option<SemVer> = None;
    let mut cur_lines: Vec<&str> = Vec::new();
    for line in body.lines() {
        if line.trim_start().starts_with("## ") {
            if !cur_lines.is_empty() {
                blocks.push((cur_ver.take(), join_block(&cur_lines)));
                cur_lines.clear();
            }
            cur_ver = parse_section_heading_version(line);
        }
        cur_lines.push(line);
    }
    if !cur_lines.is_empty() {
        blocks.push((cur_ver, join_block(&cur_lines)));
    }

    let insert_idx = blocks
        .iter()
        .position(|(ver, _)| ver.as_ref().is_some_and(|v| target_ver > v))
        .unwrap_or(blocks.len());
    blocks.insert(insert_idx, (Some(target_ver.clone()), section.to_owned()));

    let mut out = String::from("# Changelog\n\n");
    for (idx, (_, block)) in blocks.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(block);
    }
    out
}

fn join_block(lines: &[&str]) -> String {
    let mut end = lines.len();
    while end > 0 && lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    let mut joined = lines[..end].join("\n");
    joined.push('\n');
    joined
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_user_facing_commits_strips_pr_numbers_and_skips_internal_scopes() {
        assert_eq!(
            classify_commit("feat(app): zoom a PDF and jump between its pages (#1600)"),
            Some((
                ChangeKind::New,
                "Zoom a PDF and jump between its pages.".to_owned()
            ))
        );
        assert_eq!(
            classify_commit("fix!: keep saved addresses out of the log (#1603)"),
            Some((
                ChangeKind::Fixed,
                "Keep saved addresses out of the log.".to_owned()
            ))
        );
        assert_eq!(
            classify_commit("perf(search): speed up FTS5 query ranking."),
            Some((
                ChangeKind::Faster,
                "Speed up FTS5 query ranking.".to_owned()
            ))
        );
        assert_eq!(
            classify_commit("feat(site): migrate marketing site to Cloudflare (#1634)"),
            None
        );
        assert_eq!(
            classify_commit("perf(release): parallelize ThinLTO codegen (#1580)"),
            None
        );
        assert_eq!(classify_commit("chore(release): bump main to 0.4.0"), None);
    }

    #[test]
    fn inserts_sections_in_descending_semver_order_including_backports() {
        let existing = "# Changelog\n\n## 0.4.0\n\n- **New**: Big release.\n\n## 0.3.0\n\n- **New**: Native app.\n";
        let section = render_changelog_section(
            "0.3.1",
            &["fix(sync): retry failed uploads (#1640)".to_owned()],
        );
        let ver = SemVer::parse("0.3.1").expect("parse");
        let merged = insert_changelog_section(existing, &ver, &section);
        let idx_040 = merged.find("## 0.4.0").expect("0.4.0");
        let idx_031 = merged.find("## 0.3.1").expect("0.3.1");
        let idx_030 = merged.find("## 0.3.0").expect("0.3.0");
        assert!(idx_040 < idx_031 && idx_031 < idx_030, "{merged}");
    }

    #[test]
    fn merges_single_version_section_from_backport_changelog() {
        let tmp = tempfile::tempdir().expect("tempdir");
        fs::write(
            tmp.path().join("CHANGELOG.md"),
            "# Changelog\n\n## 0.4.0\n\n- **New**: Next minor.\n\n## 0.3.0\n\n- **New**: Base.\n",
        )
        .expect("write main");
        let backport_file = tmp.path().join("backport.md");
        fs::write(
            &backport_file,
            "# Changelog\n\n## 0.3.1\n\n- **Fixed**: Backport fix.\n\n## 0.3.0\n\n- **New**: Base.\n",
        )
        .expect("write backport");

        assert!(merge_changelog_section(tmp.path(), &backport_file, "0.3.1").expect("merge"));
        assert!(!merge_changelog_section(tmp.path(), &backport_file, "0.3.1").expect("idempotent"));
        let result = fs::read_to_string(tmp.path().join("CHANGELOG.md")).expect("read");
        assert!(result.contains("## 0.3.1\n\n- **Fixed**: Backport fix.\n"));
        assert!(result.find("## 0.4.0") < result.find("## 0.3.1"));
        assert!(result.find("## 0.3.1") < result.find("## 0.3.0"));
    }

    #[test]
    fn finds_highest_previous_stable_tag() {
        let target = SemVer::parse("0.4.0").expect("parse");
        let existing: HashSet<String> = [
            "v0.2.0",
            "v0.3.0",
            "v0.3.1",
            "v0.4.0-nightly.20270101.318",
            "v0.5.0",
        ]
        .into_iter()
        .map(ToOwned::to_owned)
        .collect();
        assert_eq!(
            previous_stable_tag(&target, &existing).as_deref(),
            Some("v0.3.1")
        );
    }
}
