use crate::model::{ReleaseInfo, UpdateChannel, UpdateError};
use crate::platform::TargetPlatform;
use semver::Version;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize)]
pub struct GithubRelease {
    pub tag_name: String,
    pub draft: bool,
    pub prerelease: bool,
    pub body: Option<String>,
    pub published_at: Option<String>,
    pub assets: Vec<GithubAsset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GithubAsset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
    pub digest: Option<String>,
}

/// Asset entry inside `https://dl.getinkling.dev/{latest,nightly}/manifest.json`.
#[derive(Debug, Clone, Deserialize)]
pub struct ManifestAsset {
    pub sha256: String,
    pub size: u64,
    pub url: String,
}

/// Release manifest published alongside release artifacts at `dl.getinkling.dev`.
#[derive(Debug, Clone, Deserialize)]
pub struct ReleaseManifest {
    pub version: String,
    pub tag: String,
    pub channel: String,
    pub published_at: Option<String>,
    pub assets: HashMap<String, ManifestAsset>,
}

/// Strips a leading `v` and parses a semver version from a GitHub release tag.
///
/// # Errors
/// Returns [`UpdateError::InvalidVersion`] if the tag is not valid semver.
pub fn parse_release_version(tag: &str) -> Result<Version, UpdateError> {
    let trimmed = tag.trim().trim_start_matches('v');
    Version::parse(trimmed).map_err(|err| UpdateError::InvalidVersion(tag.to_owned(), err))
}

/// Selects a matching platform update from a `manifest.json` feed, routing asset
/// downloads through `{dl_base}/{tag}/{asset}` when `dl_base` is non-empty.
///
/// # Errors
/// Returns [`UpdateError::InvalidVersion`] if either `current_version` or the
/// manifest version is invalid semver.
/// Maximum length in bytes accepted for a release asset filename.
const MAX_ASSET_NAME_BYTES: usize = 255;

/// Validates that a manifest or release asset filename is a single clean filename with no
/// directory separators, traversal sequences (`..`), drive prefixes, whitespace, or control chars.
pub fn validate_asset_name(name: &str) -> Result<(), UpdateError> {
    if name.is_empty()
        || name.len() > MAX_ASSET_NAME_BYTES
        || name == "."
        || name == ".."
        || name.starts_with('.')
        || name.contains("..")
        || name
            .bytes()
            .any(|b| b <= 0x20 || b == 0x7f || matches!(b, b'/' | b'\\' | b':' | b'\0'))
    {
        return Err(UpdateError::InvalidManifest(format!(
            "unsafe asset name `{name}`"
        )));
    }
    Ok(())
}

/// 256-byte lookup table for branchless SHA-256 hex validation:
/// `0` = invalid, `1` = lowercase hex (`0-9`, `a-f`), `3` = uppercase hex (`A-F`).
const HEX_CLASS_LUT: [u8; 256] = {
    let mut lut = [0u8; 256];
    let mut i = b'0';
    while i <= b'9' {
        lut[i as usize] = 1;
        i += 1;
    }
    let mut i = b'a';
    while i <= b'f' {
        lut[i as usize] = 1;
        i += 1;
    }
    let mut i = b'A';
    while i <= b'F' {
        lut[i as usize] = 3;
        i += 1;
    }
    lut
};

/// Validates that a manifest asset provides a non-empty, well-formed 64-character hex SHA-256 digest.
pub fn validate_manifest_sha256(raw: &str) -> Result<String, UpdateError> {
    let raw_bytes = raw.as_bytes();
    let trimmed = match (raw_bytes.first(), raw_bytes.last()) {
        (Some(&first), Some(&last))
            if first > b' ' && last > b' ' && first < 0x7F && last < 0x7F =>
        {
            raw
        }
        _ => raw.trim(),
    };
    let stripped = if trimmed.len() == 71 {
        let pfx = &trimmed.as_bytes()[..7];
        if pfx == b"sha256:" || pfx == b"SHA256:" {
            &trimmed[7..]
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    let bytes = stripped.as_bytes();
    if bytes.len() != 64 {
        return Err(UpdateError::InvalidManifest(
            "manifest asset is missing a valid 64-hex SHA-256 checksum".to_owned(),
        ));
    }
    let mut valid_mask = 1u8;
    let mut seen_bits = 0u8;
    for &b in bytes {
        let cls = HEX_CLASS_LUT[usize::from(b)];
        valid_mask &= cls;
        seen_bits |= cls;
    }
    if valid_mask == 0 {
        return Err(UpdateError::InvalidManifest(
            "manifest asset is missing a valid 64-hex SHA-256 checksum".to_owned(),
        ));
    }
    if (seen_bits & 2) == 0 {
        return Ok(stripped.to_owned());
    }
    let mut lower = [0u8; 64];
    for (dst, &src) in lower.iter_mut().zip(bytes) {
        *dst = src | (u8::from(src >= b'A') << 5);
    }
    Ok(std::str::from_utf8(&lower)
        .expect("ascii lowercase hex")
        .to_owned())
}

pub fn select_from_manifest(
    current_version: &str,
    channel: UpdateChannel,
    platform: TargetPlatform,
    manifest: &ReleaseManifest,
    dl_base: &str,
) -> Result<Option<ReleaseInfo>, UpdateError> {
    let current = parse_release_version(current_version)?;
    let ver = parse_release_version(&manifest.version)
        .or_else(|_| parse_release_version(&manifest.tag))?;

    let is_nightly_manifest =
        manifest.channel.eq_ignore_ascii_case("nightly") || !ver.pre.is_empty();
    if channel == UpdateChannel::Stable && is_nightly_manifest {
        return Ok(None);
    }
    if ver <= current {
        return Ok(None);
    }

    for name in manifest.assets.keys() {
        validate_asset_name(name)?;
    }

    let mut matching_names: Vec<&String> = manifest
        .assets
        .keys()
        .filter(|name| platform.matches_asset(name))
        .collect();
    matching_names.sort();

    let Some(asset_name) = matching_names.into_iter().next() else {
        return Ok(None);
    };
    let asset = &manifest.assets[asset_name];
    let verified_sha256 = validate_manifest_sha256(&asset.sha256)?;

    let trimmed_base = dl_base.trim().trim_end_matches('/');
    let trimmed_tag = manifest.tag.trim().trim_matches('/');
    if !trimmed_tag.is_empty() {
        validate_asset_name(trimmed_tag)?;
    }
    let asset_url = if trimmed_base.is_empty() || trimmed_tag.is_empty() {
        asset.url.clone()
    } else {
        format!("{trimmed_base}/{trimmed_tag}/{asset_name}")
    };

    Ok(Some(ReleaseInfo {
        version: ver.to_string(),
        tag_name: manifest.tag.clone(),
        notes: String::new(),
        published_at: manifest.published_at.clone(),
        asset_name: asset_name.clone(),
        asset_url,
        asset_size: asset.size,
        expected_sha256: Some(verified_sha256),
    }))
}

/// Selects the highest-version matching release newer than `current_version`.
///
/// # Errors
/// Returns [`UpdateError::InvalidVersion`] if `current_version` is invalid semver.
pub fn select_best_update(
    current_version: &str,
    channel: UpdateChannel,
    platform: TargetPlatform,
    releases: &[GithubRelease],
) -> Result<Option<ReleaseInfo>, UpdateError> {
    let current = parse_release_version(current_version)?;
    let mut best: Option<(Version, ReleaseInfo)> = None;

    for release in releases {
        if release.draft || (channel == UpdateChannel::Stable && release.prerelease) {
            continue;
        }
        let Ok(ver) = parse_release_version(&release.tag_name) else {
            continue;
        };
        if ver <= current {
            continue;
        }
        let Some(asset) = release
            .assets
            .iter()
            .find(|asset| platform.matches_asset(&asset.name))
        else {
            continue;
        };
        if best.as_ref().is_none_or(|(best_ver, _)| ver > *best_ver) {
            let expected_sha256 = asset
                .digest
                .as_deref()
                .and_then(|d| d.strip_prefix("sha256:"))
                .map(str::to_ascii_lowercase);
            best = Some((
                ver.clone(),
                ReleaseInfo {
                    version: ver.to_string(),
                    tag_name: release.tag_name.clone(),
                    notes: release.body.clone().unwrap_or_default(),
                    published_at: release.published_at.clone(),
                    asset_name: asset.name.clone(),
                    asset_url: asset.browser_download_url.clone(),
                    asset_size: asset.size,
                    expected_sha256,
                },
            ));
        }
    }

    Ok(best.map(|(_, info)| info))
}
