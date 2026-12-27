use crate::model::{ReleaseInfo, UpdateChannel, UpdateError};
use crate::platform::TargetPlatform;
use semver::Version;
use serde::Deserialize;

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

/// Strips a leading `v` and parses a semver version from a GitHub release tag.
///
/// # Errors
/// Returns [`UpdateError::InvalidVersion`] if the tag is not valid semver.
pub fn parse_release_version(tag: &str) -> Result<Version, UpdateError> {
    let trimmed = tag.trim().trim_start_matches('v');
    Version::parse(trimmed).map_err(|err| UpdateError::InvalidVersion(tag.to_owned(), err))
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
