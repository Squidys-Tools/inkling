//! `SemVer` parsing, release plan resolution, and channel promotion rules.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::fmt;

use serde::Serialize;

use super::{ReleaseChannel, bool_str};
use crate::TaskError;

const RELEASE_BRANCH_PREFIX: &str = "release-v";

#[derive(Debug, Clone, PartialEq, Eq)]
enum PreIdent {
    Num(u64),
    Alpha(String),
}

impl Ord for PreIdent {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Num(a), Self::Num(b)) => a.cmp(b),
            (Self::Num(_), Self::Alpha(_)) => Ordering::Less,
            (Self::Alpha(_), Self::Num(_)) => Ordering::Greater,
            (Self::Alpha(a), Self::Alpha(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreIdent {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SemVer {
    pub(crate) major: u64,
    pub(crate) minor: u64,
    pub(crate) patch: u64,
    pre: Vec<PreIdent>,
}

impl SemVer {
    pub(crate) fn parse(raw: &str) -> Result<Self, TaskError> {
        let trimmed = raw.trim();
        let cleaned = trimmed.strip_prefix('v').unwrap_or(trimmed);
        let without_build = cleaned.split('+').next().unwrap_or(cleaned);
        let (core, pre_raw) = match without_build.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (without_build, None),
        };
        let mut parts = core.split('.');
        let parse_num = |seg: Option<&str>| -> Result<u64, TaskError> {
            let s = seg.ok_or_else(|| TaskError::Message(format!("invalid semver: {raw:?}")))?;
            if s.is_empty()
                || (s.len() > 1 && s.starts_with('0'))
                || !s.bytes().all(|b| b.is_ascii_digit())
            {
                return Err(TaskError::Message(format!("invalid semver: {raw:?}")));
            }
            s.parse::<u64>()
                .map_err(|_| TaskError::Message(format!("invalid semver: {raw:?}")))
        };
        let major = parse_num(parts.next())?;
        let minor = parse_num(parts.next())?;
        let patch = parse_num(parts.next())?;
        if parts.next().is_some() {
            return Err(TaskError::Message(format!("invalid semver: {raw:?}")));
        }

        let mut pre = Vec::new();
        if let Some(pre_str) = pre_raw {
            if pre_str.is_empty() {
                return Err(TaskError::Message(format!("invalid semver: {raw:?}")));
            }
            for ident in pre_str.split('.') {
                if ident.is_empty()
                    || !ident
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                {
                    return Err(TaskError::Message(format!("invalid semver: {raw:?}")));
                }
                if ident.bytes().all(|b| b.is_ascii_digit()) {
                    let num = ident
                        .parse::<u64>()
                        .map_err(|_| TaskError::Message(format!("invalid semver: {raw:?}")))?;
                    pre.push(PreIdent::Num(num));
                } else {
                    pre.push(PreIdent::Alpha(ident.to_owned()));
                }
            }
        }

        Ok(Self {
            major,
            minor,
            patch,
            pre,
        })
    }

    pub(crate) fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }

    pub(crate) fn core(&self) -> String {
        format!("{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            f.write_str("-")?;
            for (i, ident) in self.pre.iter().enumerate() {
                if i > 0 {
                    f.write_str(".")?;
                }
                match ident {
                    PreIdent::Num(n) => write!(f, "{n}")?,
                    PreIdent::Alpha(s) => f.write_str(s)?,
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) enum BranchAction {
    None,
    Cut {
        release_branch: String,
        needs_version_commit: bool,
        next_main_version: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct ReleasePlan {
    pub(crate) skip: bool,
    pub(crate) mode: String,
    pub(crate) channel: String,
    pub(crate) tag: String,
    pub(crate) base_version: String,
    pub(crate) build_version: String,
    pub(crate) prerelease: bool,
    pub(crate) release_sha: String,
    pub(crate) branch_action: BranchAction,
}

impl ReleasePlan {
    pub(crate) fn github_outputs(&self) -> Vec<(&'static str, String)> {
        let (release_branch, create_branch, needs_commit, advance_main, next_main) =
            match &self.branch_action {
                BranchAction::None => (String::new(), false, false, false, String::new()),
                BranchAction::Cut {
                    release_branch,
                    needs_version_commit,
                    next_main_version,
                } => (
                    release_branch.clone(),
                    true,
                    *needs_version_commit,
                    next_main_version.is_some(),
                    next_main_version.clone().unwrap_or_default(),
                ),
            };
        vec![
            ("skip", bool_str(self.skip)),
            ("mode", self.mode.clone()),
            ("channel", self.channel.clone()),
            ("tag", self.tag.clone()),
            ("base_version", self.base_version.clone()),
            ("build_version", self.build_version.clone()),
            ("prerelease", bool_str(self.prerelease)),
            ("release_sha", self.release_sha.clone()),
            ("release_branch", release_branch),
            ("create_release_branch", bool_str(create_branch)),
            ("needs_version_commit", bool_str(needs_commit)),
            ("advance_main", bool_str(advance_main)),
            ("next_main_version", next_main),
        ]
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct PromotionFlags {
    pub(crate) is_latest_stable: bool,
    pub(crate) update_rolling_nightly: bool,
}

pub(crate) struct PlanInput<'a> {
    pub(crate) event_name: &'a str,
    pub(crate) ref_name: &'a str,
    pub(crate) ref_type: &'a str,
    pub(crate) sha: &'a str,
    pub(crate) current_version: &'a str,
    pub(crate) existing_tags: &'a HashSet<String>,
    pub(crate) head_tags: &'a HashSet<String>,
    pub(crate) run_number: &'a str,
    pub(crate) mode: &'a str,
    pub(crate) bump: &'a str,
    pub(crate) custom_version: &'a str,
    pub(crate) next_main_bump: &'a str,
    pub(crate) today: &'a str,
}

pub(crate) fn bump_semver(
    current: &str,
    bump: &str,
    custom_version: Option<&str>,
) -> Result<String, TaskError> {
    if bump == "custom" {
        let raw = custom_version
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| {
                TaskError::Message("custom version is required when bump=custom".to_owned())
            })?;
        let cleaned = raw.strip_prefix('v').unwrap_or(raw);
        let _ = SemVer::parse(cleaned)?;
        return Ok(cleaned.to_owned());
    }
    let ver = SemVer::parse(current)?;
    let trimmed = current.trim();
    let cleaned = trimmed.strip_prefix('v').unwrap_or(trimmed);
    match bump {
        "current" => Ok(cleaned.to_owned()),
        "patch" => Ok(format!("{}.{}.{}", ver.major, ver.minor, ver.patch + 1)),
        "minor" => Ok(format!("{}.{}.0", ver.major, ver.minor + 1)),
        "major" => Ok(format!("{}.0.0", ver.major + 1)),
        other => Err(TaskError::Message(format!(
            "unsupported bump kind: {other:?}"
        ))),
    }
}

pub(crate) fn resolve_plan(input: &PlanInput<'_>) -> Result<ReleasePlan, TaskError> {
    let current_ver = SemVer::parse(input.current_version)?;
    let trimmed = input.current_version.trim();
    let current_clean = trimmed.strip_prefix('v').unwrap_or(trimmed);

    if input.event_name == "push" && input.ref_type == "tag" {
        return resolve_tag_push(input, current_clean);
    }

    if input.event_name == "push"
        && input.ref_type == "branch"
        && input.ref_name.starts_with(RELEASE_BRANCH_PREFIX)
    {
        return resolve_release_branch_push(input, &current_ver, current_clean);
    }

    let is_nightly = input.event_name == "schedule"
        || (input.event_name == "workflow_dispatch"
            && (input.mode.is_empty() || input.mode == "nightly"));
    if is_nightly {
        return Ok(resolve_nightly(input, &current_ver, current_clean));
    }

    if input.event_name == "workflow_dispatch" && input.mode == "release" {
        return resolve_release_dispatch(input, &current_ver, current_clean);
    }

    Err(TaskError::Message(format!(
        "unsupported release trigger combination: event={:?}, mode={:?}, ref={:?}",
        input.event_name, input.mode, input.ref_name
    )))
}

fn resolve_release_branch_push(
    input: &PlanInput<'_>,
    current_ver: &SemVer,
    current_clean: &str,
) -> Result<ReleasePlan, TaskError> {
    // Creating a release-v* branch at an already-tagged commit is a no-op.
    let already_tagged = input
        .head_tags
        .iter()
        .any(|tag| tag.starts_with('v') && !tag.contains("-nightly."));
    if already_tagged {
        return Ok(ReleasePlan {
            skip: true,
            mode: "backport-skip".to_owned(),
            channel: "stable".to_owned(),
            tag: String::new(),
            base_version: current_clean.to_owned(),
            build_version: current_clean.to_owned(),
            prerelease: false,
            release_sha: input.sha.to_owned(),
            branch_action: BranchAction::None,
        });
    }

    // Automatically pick the next patch version in this MAJOR.MINOR line.
    let highest_patch = input
        .existing_tags
        .iter()
        .filter(|tag| tag.starts_with('v'))
        .filter_map(|tag| SemVer::parse(tag).ok())
        .filter(|v| {
            !v.is_prerelease() && v.major == current_ver.major && v.minor == current_ver.minor
        })
        .map(|v| v.patch)
        .max()
        .unwrap_or(current_ver.patch);
    let next_patch = highest_patch.max(current_ver.patch) + 1;
    let release_version = format!("{}.{}.{next_patch}", current_ver.major, current_ver.minor);
    let release_tag = format!("v{release_version}");
    if input.existing_tags.contains(&release_tag) {
        return Err(TaskError::Message(format!(
            "computed backport tag {release_tag} already exists"
        )));
    }

    Ok(ReleasePlan {
        skip: false,
        mode: "backport".to_owned(),
        channel: "stable".to_owned(),
        tag: release_tag,
        base_version: release_version.clone(),
        build_version: release_version.clone(),
        prerelease: false,
        release_sha: input.sha.to_owned(),
        branch_action: BranchAction::Cut {
            release_branch: format!("{RELEASE_BRANCH_PREFIX}{release_version}"),
            needs_version_commit: true,
            next_main_version: None,
        },
    })
}

fn resolve_tag_push(input: &PlanInput<'_>, current_clean: &str) -> Result<ReleasePlan, TaskError> {
    if !input.ref_name.starts_with('v') || input.ref_name.contains("-nightly.") {
        return Err(TaskError::Message(format!(
            "refusing to run tag release for {:?}",
            input.ref_name
        )));
    }
    let tag_ver = SemVer::parse(input.ref_name)?;
    let tag_clean = input.ref_name.strip_prefix('v').unwrap_or(input.ref_name);
    if tag_clean != current_clean {
        return Err(TaskError::Message(format!(
            "tag {} does not match VERSION ({current_clean}); update VERSION before tagging or run workflow_dispatch in release mode",
            input.ref_name
        )));
    }
    Ok(ReleasePlan {
        skip: false,
        mode: "tag".to_owned(),
        channel: "stable".to_owned(),
        tag: input.ref_name.to_owned(),
        base_version: current_clean.to_owned(),
        build_version: tag_clean.to_owned(),
        prerelease: tag_ver.is_prerelease(),
        release_sha: input.sha.to_owned(),
        branch_action: BranchAction::None,
    })
}

fn resolve_nightly(
    input: &PlanInput<'_>,
    current_ver: &SemVer,
    current_clean: &str,
) -> ReleasePlan {
    let nightly_core = if input
        .existing_tags
        .contains(&format!("v{}", current_ver.core()))
    {
        format!(
            "{}.{}.{}",
            current_ver.major,
            current_ver.minor,
            current_ver.patch + 1
        )
    } else {
        current_ver.core()
    };
    let build_version = format!(
        "{nightly_core}-nightly.{}.{}",
        input.today, input.run_number
    );
    ReleasePlan {
        skip: false,
        mode: "nightly".to_owned(),
        channel: "nightly".to_owned(),
        tag: format!("v{build_version}"),
        base_version: current_clean.to_owned(),
        build_version,
        prerelease: true,
        release_sha: input.sha.to_owned(),
        branch_action: BranchAction::None,
    }
}

fn resolve_release_dispatch(
    input: &PlanInput<'_>,
    current_ver: &SemVer,
    current_clean: &str,
) -> Result<ReleasePlan, TaskError> {
    if input.ref_name != "main" && !input.ref_name.starts_with(RELEASE_BRANCH_PREFIX) {
        return Err(TaskError::Message(format!(
            "stable releases must be triggered from 'main' or a '{RELEASE_BRANCH_PREFIX}*' branch (got {:?})",
            input.ref_name
        )));
    }
    let effective_bump = if input.bump.is_empty() {
        "current"
    } else {
        input.bump
    };
    let custom = (!input.custom_version.is_empty()).then_some(input.custom_version);
    let release_version = bump_semver(current_clean, effective_bump, custom)?;
    let release_ver = SemVer::parse(&release_version)?;
    let release_tag = format!("v{release_version}");
    if input.existing_tags.contains(&release_tag) {
        let hint = if effective_bump == "current" {
            "choose bump=patch/minor/major/custom"
        } else {
            "pick a newer version"
        };
        return Err(TaskError::Message(format!(
            "tag {release_tag} already exists ({hint})"
        )));
    }

    let next_main_version = if input.ref_name == "main" && !release_ver.is_prerelease() {
        if !matches!(input.next_main_bump, "minor" | "patch") {
            return Err(TaskError::Message(format!(
                "next_main_bump must be 'minor' or 'patch', got {:?}",
                input.next_main_bump
            )));
        }
        let candidate = bump_semver(&release_version, input.next_main_bump, None)?;
        (SemVer::parse(&candidate)? > *current_ver).then_some(candidate)
    } else {
        None
    };

    Ok(ReleasePlan {
        skip: false,
        mode: "release".to_owned(),
        channel: "stable".to_owned(),
        tag: release_tag,
        base_version: release_version.clone(),
        build_version: release_version.clone(),
        prerelease: release_ver.is_prerelease(),
        release_sha: input.sha.to_owned(),
        branch_action: BranchAction::Cut {
            release_branch: format!("{RELEASE_BRANCH_PREFIX}{release_version}"),
            needs_version_commit: release_version != current_clean,
            next_main_version,
        },
    })
}

pub(crate) fn compute_promotion_flags(
    channel: ReleaseChannel,
    build_version: &str,
    prerelease: bool,
    existing_tags: &HashSet<String>,
    current_nightly_version: Option<&str>,
) -> Result<PromotionFlags, TaskError> {
    let ver = SemVer::parse(build_version)?;

    if channel == ReleaseChannel::Nightly {
        return Ok(PromotionFlags {
            is_latest_stable: false,
            update_rolling_nightly: true,
        });
    }

    if prerelease || ver.is_prerelease() {
        return Ok(PromotionFlags {
            is_latest_stable: false,
            update_rolling_nightly: false,
        });
    }

    let highest_stable = existing_tags
        .iter()
        .filter(|tag| tag.starts_with('v'))
        .filter_map(|tag| SemVer::parse(tag).ok())
        .filter(|v| !v.is_prerelease())
        .max();

    let is_latest_stable = highest_stable.is_none_or(|highest| ver >= highest);
    let update_rolling_nightly = is_latest_stable
        && current_nightly_version
            .and_then(|v| SemVer::parse(v).ok())
            .is_none_or(|nightly_ver| ver >= nightly_ver);

    Ok(PromotionFlags {
        is_latest_stable,
        update_rolling_nightly,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(items: &[&str]) -> HashSet<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn semver_precedence_and_bumping() {
        let ordered = [
            "0.3.0",
            "0.3.1-nightly.20270101.318",
            "0.3.1-nightly.20270102.319",
            "0.3.1",
            "0.4.0-nightly.20270101.318",
            "0.4.0-rc.1",
            "0.4.0-rc.2",
            "0.4.0",
            "1.0.0",
        ];
        let parsed: Vec<SemVer> = ordered
            .iter()
            .map(|v| SemVer::parse(v).expect("parse semver"))
            .collect();
        for pair in parsed.windows(2) {
            assert!(pair[0] < pair[1], "{} < {}", pair[0], pair[1]);
        }
        assert_eq!(bump_semver("0.3.0", "patch", None).expect("patch"), "0.3.1");
        assert_eq!(bump_semver("0.3.0", "minor", None).expect("minor"), "0.4.0");
        assert_eq!(bump_semver("0.3.0", "major", None).expect("major"), "1.0.0");
        assert_eq!(
            bump_semver("0.4.0", "custom", Some("v0.4.1-rc.1")).expect("custom"),
            "0.4.1-rc.1"
        );
    }

    #[test]
    fn nightly_plan_uses_main_ahead_version_and_falls_back_when_tagged() {
        let empty = tags(&[]);
        let ahead = resolve_plan(&PlanInput {
            event_name: "schedule",
            ref_name: "main",
            ref_type: "branch",
            sha: "deadbeef",
            current_version: "0.4.0",
            existing_tags: &tags(&["v0.3.0"]),
            head_tags: &empty,
            run_number: "319",
            mode: "",
            bump: "current",
            custom_version: "",
            next_main_bump: "minor",
            today: "20270102",
        })
        .expect("ahead plan");
        assert!(!ahead.skip);
        assert_eq!(ahead.channel, "nightly");
        assert_eq!(ahead.build_version, "0.4.0-nightly.20270102.319");
        assert_eq!(ahead.tag, "v0.4.0-nightly.20270102.319");
        assert_eq!(ahead.branch_action, BranchAction::None);

        let fallback = resolve_plan(&PlanInput {
            event_name: "schedule",
            ref_name: "main",
            ref_type: "branch",
            sha: "deadbeef",
            current_version: "0.3.0",
            existing_tags: &tags(&["v0.3.0"]),
            head_tags: &empty,
            run_number: "319",
            mode: "",
            bump: "current",
            custom_version: "",
            next_main_bump: "minor",
            today: "20270102",
        })
        .expect("fallback plan");
        assert_eq!(fallback.build_version, "0.3.1-nightly.20270102.319");
    }

    #[test]
    fn release_from_main_cuts_branch_and_advances_main() {
        let empty = tags(&[]);
        let plan = resolve_plan(&PlanInput {
            event_name: "workflow_dispatch",
            ref_name: "main",
            ref_type: "branch",
            sha: "abc123",
            current_version: "0.4.0",
            existing_tags: &tags(&["v0.3.0"]),
            head_tags: &empty,
            run_number: "320",
            mode: "release",
            bump: "current",
            custom_version: "",
            next_main_bump: "minor",
            today: "20270102",
        })
        .expect("release plan");
        assert!(!plan.skip);
        assert_eq!(plan.tag, "v0.4.0");
        assert_eq!(
            plan.branch_action,
            BranchAction::Cut {
                release_branch: "release-v0.4.0".to_owned(),
                needs_version_commit: false,
                next_main_version: Some("0.5.0".to_owned()),
            }
        );
    }

    #[test]
    fn backport_push_on_release_branch_auto_cuts_next_patch_and_skips_tagged_head() {
        let empty = tags(&[]);
        let auto = resolve_plan(&PlanInput {
            event_name: "push",
            ref_name: "release-v0.3.0",
            ref_type: "branch",
            sha: "def456",
            current_version: "0.3.0",
            existing_tags: &tags(&["v0.3.0", "v0.3.1", "v0.4.0"]),
            head_tags: &empty,
            run_number: "321",
            mode: "",
            bump: "current",
            custom_version: "",
            next_main_bump: "minor",
            today: "20270102",
        })
        .expect("auto backport plan");
        assert!(!auto.skip);
        assert_eq!(auto.tag, "v0.3.2");
        assert_eq!(
            auto.branch_action,
            BranchAction::Cut {
                release_branch: "release-v0.3.2".to_owned(),
                needs_version_commit: true,
                next_main_version: None,
            }
        );

        let skipped = resolve_plan(&PlanInput {
            event_name: "push",
            ref_name: "release-v0.3.0",
            ref_type: "branch",
            sha: "def456",
            current_version: "0.3.0",
            existing_tags: &tags(&["v0.3.0"]),
            head_tags: &tags(&["v0.3.0"]),
            run_number: "322",
            mode: "",
            bump: "current",
            custom_version: "",
            next_main_bump: "minor",
            today: "20270102",
        })
        .expect("skipped tagged branch push");
        assert!(skipped.skip);
    }

    #[test]
    fn backport_release_from_version_branch_never_advances_main() {
        let empty = tags(&[]);
        let plan = resolve_plan(&PlanInput {
            event_name: "workflow_dispatch",
            ref_name: "release-v0.3.0",
            ref_type: "branch",
            sha: "def456",
            current_version: "0.3.0",
            existing_tags: &tags(&["v0.3.0", "v0.4.0"]),
            head_tags: &empty,
            run_number: "321",
            mode: "release",
            bump: "patch",
            custom_version: "",
            next_main_bump: "minor",
            today: "20270102",
        })
        .expect("backport plan");
        assert_eq!(plan.tag, "v0.3.1");
        assert_eq!(
            plan.branch_action,
            BranchAction::Cut {
                release_branch: "release-v0.3.1".to_owned(),
                needs_version_commit: true,
                next_main_version: None,
            }
        );
    }

    #[test]
    fn rejects_invalid_release_branches_and_duplicate_tags() {
        let empty = tags(&[]);
        assert!(
            resolve_plan(&PlanInput {
                event_name: "workflow_dispatch",
                ref_name: "feat/random",
                ref_type: "branch",
                sha: "abc",
                current_version: "0.4.0",
                existing_tags: &empty,
                head_tags: &empty,
                run_number: "1",
                mode: "release",
                bump: "current",
                custom_version: "",
                next_main_bump: "minor",
                today: "20270102",
            })
            .is_err()
        );

        assert!(
            resolve_plan(&PlanInput {
                event_name: "workflow_dispatch",
                ref_name: "main",
                ref_type: "branch",
                sha: "abc",
                current_version: "0.3.0",
                existing_tags: &tags(&["v0.3.0"]),
                head_tags: &empty,
                run_number: "1",
                mode: "release",
                bump: "current",
                custom_version: "",
                next_main_bump: "minor",
                today: "20270102",
            })
            .is_err()
        );
    }

    #[test]
    fn promotion_flags_protect_latest_and_nightly_on_backports() {
        let older_backport = compute_promotion_flags(
            ReleaseChannel::Stable,
            "0.3.1",
            false,
            &tags(&["v0.3.0", "v0.3.1", "v0.4.0"]),
            Some("0.5.0-nightly.20270105.400"),
        )
        .expect("flags");
        assert!(!older_backport.is_latest_stable);
        assert!(!older_backport.update_rolling_nightly);

        let patch_before_minor = compute_promotion_flags(
            ReleaseChannel::Stable,
            "0.3.1",
            false,
            &tags(&["v0.3.0", "v0.3.1"]),
            Some("0.4.0-nightly.20270102.319"),
        )
        .expect("flags");
        assert!(patch_before_minor.is_latest_stable);
        assert!(!patch_before_minor.update_rolling_nightly);

        let minor_stable = compute_promotion_flags(
            ReleaseChannel::Stable,
            "0.4.0",
            false,
            &tags(&["v0.3.0", "v0.4.0"]),
            Some("0.4.0-nightly.20270102.319"),
        )
        .expect("flags");
        assert!(minor_stable.is_latest_stable);
        assert!(minor_stable.update_rolling_nightly);
    }
}
