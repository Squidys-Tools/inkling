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

    let trimmed_base = dl_base.trim().trim_end_matches('/');
    let trimmed_tag = manifest.tag.trim().trim_matches('/');
    let asset_url = if trimmed_base.is_empty() || trimmed_tag.is_empty() {
        asset.url.clone()
    } else {
        format!("{trimmed_base}/{trimmed_tag}/{asset_name}")
    };

    let sha_trimmed = asset.sha256.trim();
    let expected_sha256 = (!sha_trimmed.is_empty()).then(|| {
        sha_trimmed
            .strip_prefix("sha256:")
            .unwrap_or(sha_trimmed)
            .to_ascii_lowercase()
    });

    Ok(Some(ReleaseInfo {
        version: ver.to_string(),
        tag_name: manifest.tag.clone(),
        notes: String::new(),
        published_at: manifest.published_at.clone(),
        asset_name: asset_name.clone(),
        asset_url,
        asset_size: asset.size,
        expected_sha256,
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
