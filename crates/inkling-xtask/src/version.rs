//! Unified repository `VERSION` validation, synchronization, and semver bumping.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::{BumpKind, TaskError};

/// Validates a semantic version string (`MAJOR.MINOR.PATCH` with optional prerelease/build suffix).
pub(crate) fn is_valid_semver(version: &str) -> bool {
    let Some((core, rest)) = split_semver_core(version) else {
        return false;
    };
    let mut parts = core.split('.');
    let valid_core = parts.next().is_some_and(is_ascii_digits)
        && parts.next().is_some_and(is_ascii_digits)
        && parts.next().is_some_and(is_ascii_digits)
        && parts.next().is_none();
    if !valid_core {
        return false;
    }
    rest.is_empty()
        || rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
}

fn split_semver_core(version: &str) -> Option<(&str, &str)> {
    if version.is_empty() {
        return None;
    }
    match version.find(['-', '+']) {
        Some(idx) => {
            let suffix = &version[idx + 1..];
            (!suffix.is_empty()).then_some((&version[..idx], suffix))
        }
        None => Some((version, "")),
    }
}

fn is_ascii_digits(segment: &str) -> bool {
    !segment.is_empty() && segment.bytes().all(|b| b.is_ascii_digit())
}

/// Reads and validates the root `VERSION` file.
pub(crate) fn read_root_version(root: &Path) -> Result<String, TaskError> {
    let raw = fs::read_to_string(root.join("VERSION"))?;
    let version = raw.trim().to_owned();
    if !is_valid_semver(&version) {
        return Err(TaskError::Message(format!(
            "Invalid VERSION \"{version}\" — expected semver (e.g. 0.2.1)."
        )));
    }
    Ok(version)
}

/// Chrome MV3 `manifest_version` 3 requires a 1-4 dot-separated numeric version.
pub(crate) fn chrome_manifest_version(version: &str) -> &str {
    version.split(['-', '+']).next().unwrap_or(version)
}

/// Computes the next semver version for `bump`.
pub(crate) fn compute_next_version(
    current: &str,
    bump: BumpKind,
    custom: Option<&str>,
) -> Result<String, TaskError> {
    if matches!(bump, BumpKind::Custom) {
        let next = custom
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| {
                TaskError::Message("--custom-version is required for custom bump".to_owned())
            })?;
        if !is_valid_semver(next) {
            return Err(TaskError::Message(format!(
                "Invalid custom semver version: {next}"
            )));
        }
        return Ok(next.to_owned());
    }
    let core = chrome_manifest_version(current);
    let mut parts = core.split('.');
    let major: u64 = parts
        .next()
        .and_then(|p| p.parse().ok())
        .ok_or_else(|| TaskError::Message(format!("invalid major version in {current}")))?;
    let minor: u64 = parts
        .next()
        .and_then(|p| p.parse().ok())
        .ok_or_else(|| TaskError::Message(format!("invalid minor version in {current}")))?;
    let patch: u64 = parts
        .next()
        .and_then(|p| p.parse().ok())
        .ok_or_else(|| TaskError::Message(format!("invalid patch version in {current}")))?;
    Ok(match bump {
        BumpKind::Major => format!("{}.0.0", major + 1),
        BumpKind::Minor => format!("{major}.{}.0", minor + 1),
        BumpKind::Patch => format!("{major}.{minor}.{}", patch + 1),
        BumpKind::Custom => unreachable!(),
    })
}

pub(crate) fn collect_json_targets(root: &Path) -> Vec<PathBuf> {
    let mut targets = vec![
        root.join("package.json"),
        root.join("apps/extension/manifest.chrome.json"),
    ];
    for dir in ["packages", "apps"] {
        let base = root.join(dir);
        let Ok(entries) = fs::read_dir(&base) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let pkg = path.join("package.json");
                if pkg.is_file() {
                    targets.push(pkg);
                }
            }
        }
    }
    targets.retain(|p| p.is_file());
    targets.sort();
    targets
}

fn check_or_sync_cargo_toml(
    root: &Path,
    expected: &str,
    sync: bool,
) -> Result<Option<String>, TaskError> {
    let cargo_path = root.join("Cargo.toml");
    if !cargo_path.is_file() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&cargo_path)?;
    let mut in_workspace_pkg = false;
    let mut found_version: Option<String> = None;
    let mut updated_lines = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_workspace_pkg = trimmed == "[workspace.package]";
        }
        if in_workspace_pkg
            && found_version.is_none()
            && let Some(rest) = trimmed.strip_prefix("version")
            && let Some(rhs) = rest.trim_start().strip_prefix('=')
        {
            let value = rhs.trim().trim_matches('"');
            found_version = Some(value.to_owned());
            if sync && value != expected {
                updated_lines.push(format!("version = \"{expected}\""));
                continue;
            }
        }
        updated_lines.push(line.to_owned());
    }

    match found_version {
        None => Ok(Some(
            "Cargo.toml: missing [workspace.package] version".to_owned(),
        )),
        Some(actual) if actual != expected => {
            if sync {
                let mut out = updated_lines.join("\n");
                if raw.ends_with('\n') {
                    out.push('\n');
                }
                fs::write(&cargo_path, out)?;
                Ok(None)
            } else {
                Ok(Some(format!(
                    "Cargo.toml: found {actual}, expected {expected}"
                )))
            }
        }
        Some(_) => Ok(None),
    }
}

pub(crate) fn check_or_sync_versions(root: &Path, sync: bool) -> Result<Vec<String>, TaskError> {
    let expected = read_root_version(root)?;
    let chrome_expected = chrome_manifest_version(&expected);
    let mut mismatches = Vec::new();

    if let Some(msg) = check_or_sync_cargo_toml(root, &expected, sync)? {
        mismatches.push(msg);
    }

    for file in collect_json_targets(root) {
        let raw = fs::read_to_string(&file)?;
        let mut data: serde_json::Value = serde_json::from_str(&raw)?;
        let want = if file.ends_with("manifest.chrome.json") {
            chrome_expected
        } else {
            expected.as_str()
        };
        let actual = data.get("version").and_then(serde_json::Value::as_str);
        if actual != Some(want) {
            if sync {
                let updated =
                    replace_json_version_in_place(&raw, actual, want).unwrap_or_else(|| {
                        if let Some(obj) = data.as_object_mut() {
                            obj.insert(
                                "version".to_owned(),
                                serde_json::Value::String(want.to_owned()),
                            );
                        }
                        let mut formatted = serde_json::to_string_pretty(&data).unwrap_or_default();
                        formatted.push('\n');
                        formatted
                    });
                fs::write(&file, updated)?;
            } else {
                mismatches.push(format!(
                    "{}: found {}, expected {want}",
                    file.display(),
                    actual.unwrap_or("<missing>")
                ));
            }
        }
    }

    Ok(mismatches)
}

/// Replaces the `"version": "<actual>"` JSON field in place so `oxfmt` formatting
/// of surrounding arrays and keys is preserved verbatim.
fn replace_json_version_in_place(raw: &str, actual: Option<&str>, want: &str) -> Option<String> {
    let old = actual?;
    let needle = format!("\"version\": \"{old}\"");
    let replacement = format!("\"version\": \"{want}\"");
    let idx = raw.find(&needle)?;
    let mut out = String::with_capacity(raw.len() + want.len());
    out.push_str(&raw[..idx]);
    out.push_str(&replacement);
    out.push_str(&raw[idx + needle.len()..]);
    serde_json::from_str::<serde_json::Value>(&out).ok()?;
    Some(out)
}

pub(crate) fn run_check(root: &Path) -> Result<(), TaskError> {
    let mismatches = check_or_sync_versions(root, false)?;
    if !mismatches.is_empty() {
        let mut msg = String::from("Version drift detected against root VERSION file:");
        for line in mismatches {
            msg.push_str("\n  - ");
            msg.push_str(&line);
        }
        msg.push_str(
            "\nRun `cargo run -p inkling-xtask -- version --sync` to align all manifests.",
        );
        return Err(TaskError::Message(msg));
    }
    println!("All manifests match VERSION {}", read_root_version(root)?);
    Ok(())
}

pub(crate) fn run_sync(root: &Path) -> Result<(), TaskError> {
    check_or_sync_versions(root, true)?;
    println!(
        "Synced all manifests to VERSION {}",
        read_root_version(root)?
    );
    Ok(())
}

pub(crate) fn bump_and_sync(
    root: &Path,
    bump: BumpKind,
    custom: Option<&str>,
) -> Result<(), TaskError> {
    let previous = read_root_version(root)?;
    let next = compute_next_version(&previous, bump, custom)?;
    fs::write(root.join("VERSION"), format!("{next}\n"))?;
    check_or_sync_versions(root, true)?;
    run_check(root)?;

    let tag = format!("v{next}");
    if let Ok(output_path) = std::env::var("GITHUB_OUTPUT") {
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(output_path)?;
        writeln!(f, "previous={previous}")?;
        writeln!(f, "next={next}")?;
        writeln!(f, "tag={tag}")?;
    }
    println!("Bumped VERSION {previous} -> {next} (tag {tag})");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_semver_and_chrome_versions() {
        assert!(is_valid_semver("0.2.1"));
        assert!(is_valid_semver("1.0.0-beta.1"));
        assert!(is_valid_semver("2.3.4+build.9"));
        assert!(!is_valid_semver("0.2"));
        assert!(!is_valid_semver("v0.2.1"));
        assert!(!is_valid_semver("0.2.1-"));
        assert_eq!(chrome_manifest_version("1.2.3-rc.1"), "1.2.3");
        assert_eq!(chrome_manifest_version("0.2.1"), "0.2.1");
    }

    #[test]
    fn computes_next_versions() {
        assert_eq!(
            compute_next_version("0.2.1", BumpKind::Patch, None).expect("patch"),
            "0.2.2"
        );
        assert_eq!(
            compute_next_version("0.2.1", BumpKind::Minor, None).expect("minor"),
            "0.3.0"
        );
        assert_eq!(
            compute_next_version("0.2.1", BumpKind::Major, None).expect("major"),
            "1.0.0"
        );
        assert_eq!(
            compute_next_version("0.2.1", BumpKind::Custom, Some("2.0.0-rc.1")).expect("custom"),
            "2.0.0-rc.1"
        );
    }

    #[test]
    fn checks_and_syncs_workspace_manifests() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join("VERSION"), "0.4.0\n").expect("write VERSION");
        fs::write(
            dir.path().join("Cargo.toml"),
            "[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"0.3.0\"\nedition = \"2024\"\n",
        )
        .expect("write Cargo.toml");
        fs::write(
            dir.path().join("package.json"),
            "{\n  \"name\": \"test\",\n  \"version\": \"0.3.0\"\n}\n",
        )
        .expect("write package.json");
        fs::create_dir_all(dir.path().join("apps/extension")).expect("mkdir");
        fs::write(
            dir.path().join("apps/extension/manifest.chrome.json"),
            "{\n  \"manifest_version\": 3,\n  \"version\": \"0.3.0\"\n}\n",
        )
        .expect("write chrome manifest");

        let drift = check_or_sync_versions(dir.path(), false).expect("check");
        assert_eq!(drift.len(), 3);

        check_or_sync_versions(dir.path(), true).expect("sync");
        let after = check_or_sync_versions(dir.path(), false).expect("recheck");
        assert!(after.is_empty(), "expected clean sync, got {after:?}");
    }
}
