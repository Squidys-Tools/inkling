//! Zero-dependency `Cargo.lock` and workspace `Cargo.toml` metadata parsers.

use super::{BomError, LockPackage, UNKNOWN_LICENSE, WorkspaceMetadata, normalize_spdx_license};

/// Parses all `[[package]]` stanzas from a `Cargo.lock` document deterministically.
pub fn parse_cargo_lock(contents: &str) -> Result<Vec<LockPackage>, BomError> {
    let mut packages = Vec::new();
    let mut in_package = false;
    let mut name: Option<String> = None;
    let mut version: Option<String> = None;
    let mut source: Option<String> = None;
    let mut checksum: Option<String> = None;

    let flush = |packages: &mut Vec<LockPackage>,
                 name: &mut Option<String>,
                 version: &mut Option<String>,
                 source: &mut Option<String>,
                 checksum: &mut Option<String>|
     -> Result<(), BomError> {
        let Some(pkg_name) = name.take() else {
            return Err(BomError::InvalidLockfile(
                "[[package]] entry missing `name`".to_owned(),
            ));
        };
        let Some(pkg_version) = version.take() else {
            return Err(BomError::InvalidLockfile(format!(
                "[[package]] entry `{pkg_name}` missing `version`"
            )));
        };
        packages.push(LockPackage {
            name: pkg_name,
            version: pkg_version,
            source: source.take(),
            checksum: checksum.take(),
        });
        Ok(())
    };

    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[package]]" {
            if in_package {
                flush(
                    &mut packages,
                    &mut name,
                    &mut version,
                    &mut source,
                    &mut checksum,
                )?;
            }
            in_package = true;
            continue;
        }
        if line.starts_with('[') {
            if in_package {
                flush(
                    &mut packages,
                    &mut name,
                    &mut version,
                    &mut source,
                    &mut checksum,
                )?;
                in_package = false;
            }
            continue;
        }
        if !in_package {
            continue;
        }
        if let Some((key, val)) = parse_toml_string_assignment(line) {
            match key {
                "name" => name = Some(val),
                "version" => version = Some(val),
                "source" => source = Some(val),
                "checksum" => checksum = Some(val),
                _ => {}
            }
        }
    }

    if in_package {
        flush(
            &mut packages,
            &mut name,
            &mut version,
            &mut source,
            &mut checksum,
        )?;
    }

    Ok(packages)
}

/// Parses `[workspace]` members and `[workspace.package]` version/license from root `Cargo.toml`.
pub fn parse_workspace_metadata(contents: &str) -> Result<WorkspaceMetadata, BomError> {
    let mut section = String::new();
    let mut version: Option<String> = None;
    let mut license: Option<String> = None;
    let mut members: Vec<String> = Vec::new();
    let mut in_members_array = false;

    for raw_line in contents.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            line.trim_matches(['[', ']'])
                .trim()
                .clone_into(&mut section);
            in_members_array = false;
            continue;
        }

        if section == "workspace" {
            if in_members_array {
                extract_quoted_items(line, &mut members);
                if line.contains(']') {
                    in_members_array = false;
                }
            } else if let Some(rest) = line.strip_prefix("members")
                && let Some((_, rhs)) = rest.split_once('=')
            {
                extract_quoted_items(rhs, &mut members);
                if !rhs.contains(']') {
                    in_members_array = true;
                }
            }
        } else if section == "workspace.package"
            && let Some((key, val)) = parse_toml_string_assignment(line)
        {
            match key {
                "version" => version = Some(val),
                "license" => license = Some(val),
                _ => {}
            }
        }
    }

    let app_version = version.ok_or_else(|| {
        BomError::InvalidManifest("missing `[workspace.package].version`".to_owned())
    })?;
    let normalized_license = license
        .as_deref()
        .map_or_else(|| UNKNOWN_LICENSE.to_owned(), normalize_spdx_license);

    Ok(WorkspaceMetadata {
        version: app_version,
        license: normalized_license,
        members,
    })
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_quotes = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_quotes => escaped = true,
            '"' => in_quotes = !in_quotes,
            '#' if !in_quotes => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn parse_toml_string_assignment(line: &str) -> Option<(&str, String)> {
    let (lhs, rhs) = line.split_once('=')?;
    let key = lhs.trim();
    let value_raw = rhs.trim();
    let inner = value_raw.strip_prefix('"')?.strip_suffix('"')?;
    Some((key, unescape_toml_basic_string(inner)))
}

fn unescape_toml_basic_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') | None => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn extract_quoted_items(segment: &str, out: &mut Vec<String>) {
    let mut chars = segment.chars();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            let mut item = String::new();
            for inner in chars.by_ref() {
                if inner == '"' {
                    break;
                }
                item.push(inner);
            }
            if !item.is_empty() {
                out.push(item);
            }
        }
    }
}
