//! Automated `CHANGELOG.md` generation compatible with `apps/site/recentHistory.ts`.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

use super::plan::SemVer;
use crate::TaskError;

const MAX_ITEMS_PER_RELEASE: usize = 25;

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

/// Generates and prepends a `## <version>` section in `CHANGELOG.md` when missing.
/// Returns `Ok(true)` if `CHANGELOG.md` was modified, `Ok(false)` if the section already exists.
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
    let updated = insert_changelog_section(&current, &section);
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

fn classify_commit(subject: &str) -> Option<(ChangeKind, String)> {
    let cleaned = subject.replace("[skip ci]", "");
    let trimmed = cleaned.trim();
    let (prefix, rest) = trimmed.split_once(':')?;
    let kind_raw = prefix
        .split('(')
        .next()
        .unwrap_or(prefix)
        .trim_end_matches('!')
        .trim()
        .to_ascii_lowercase();
    let kind = match kind_raw.as_str() {
        "feat" => ChangeKind::New,
        "fix" => ChangeKind::Fixed,
        "perf" => ChangeKind::Faster,
        _ => return None,
    };
    let summary = rest.trim();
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

fn insert_changelog_section(existing: &str, section: &str) -> String {
    let trimmed = existing.trim_start();
    if let Some(rest) = trimmed.strip_prefix("# Changelog") {
        let remainder = rest.trim_start_matches(['\r', '\n']);
        if remainder.is_empty() {
            return format!("# Changelog\n\n{section}");
        }
        return format!("# Changelog\n\n{section}\n{remainder}");
    }
    if trimmed.is_empty() {
        format!("# Changelog\n\n{section}")
    } else {
        format!("# Changelog\n\n{section}\n{trimmed}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_conventional_commits_and_skips_noise() {
        assert_eq!(
            classify_commit("feat(app): zoom a PDF and jump between its pages (#1600)"),
            Some((
                ChangeKind::New,
                "Zoom a PDF and jump between its pages (#1600).".to_owned()
            ))
        );
        assert_eq!(
            classify_commit("fix(release)!: publish the Windows installer again"),
            Some((
                ChangeKind::Fixed,
                "Publish the Windows installer again.".to_owned()
            ))
        );
        assert_eq!(
            classify_commit("perf(search): speed up FTS5 query ranking."),
            Some((
                ChangeKind::Faster,
                "Speed up FTS5 query ranking.".to_owned()
            ))
        );
        assert_eq!(classify_commit("chore(release): bump main to 0.4.0"), None);
        assert_eq!(classify_commit("ci: split workflows"), None);
    }

    #[test]
    fn inserts_new_release_section_below_header_without_clobbering_existing() {
        let existing = "# Changelog\n\n## 0.3.0\n\n- **New**: Native app.\n";
        let section = render_changelog_section(
            "0.4.0",
            &[
                "feat(reader): add footnote numbering (#1631)".to_owned(),
                "fix(sync): retry failed uploads (#1640)".to_owned(),
                "chore(deps): bump serde".to_owned(),
            ],
        );
        let merged = insert_changelog_section(existing, &section);
        assert!(merged.starts_with(
            "# Changelog\n\n## 0.4.0\n\n- **New**: Add footnote numbering (#1631).\n- **Fixed**: Retry failed uploads (#1640).\n\n## 0.3.0\n"
        ));
        assert!(has_version_heading(&merged, "0.4.0"));
        assert!(has_version_heading(&merged, "0.3.0"));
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
