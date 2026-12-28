use super::*;

#[test]
fn validates_and_rejects_malformed_sha256_digests() {
    let valid_upper = "ABCDEF0123456789".repeat(4);
    assert_eq!(
        validate_sha256_hex(&valid_upper).expect("valid"),
        valid_upper.to_ascii_lowercase()
    );
    assert_eq!(
        validate_sha256_hex(&format!("sha256:{valid_upper}")).expect("prefixed"),
        valid_upper.to_ascii_lowercase()
    );

    for malformed in [
        "",
        "   ",
        "abcdef",
        &"g".repeat(64),
        &"a".repeat(63),
        &"a".repeat(65),
        "sha256:short",
    ] {
        assert!(
            matches!(
                validate_sha256_hex(malformed),
                Err(UpdateError::ChecksumMismatch { .. })
            ),
            "expected rejection for `{malformed}`"
        );
    }
}

#[test]
fn default_github_repo_targets_getinkling_org() {
    assert_eq!(DEFAULT_GITHUB_REPO, "getinkling/inkling");
    let controller = UpdateController::new("0.1.0", PathBuf::from("/tmp/inkling-test"));
    assert_eq!(controller.repo, "getinkling/inkling");
}

#[test]
fn throttles_download_progress_broadcasts_between_chunk_steps() {
    let total = 1024 * 1024;
    assert!(should_emit_download_progress(4096, 0, total));
    assert!(!should_emit_download_progress(8192, 4096, total));
    assert!(should_emit_download_progress(
        4096 + PROGRESS_REPORT_STEP_BYTES,
        4096,
        total
    ));
    assert!(should_emit_download_progress(total, total - 1024, total));
}

#[test]
fn enforces_https_only_update_urls_with_explicit_loopback_exception() {
    assert!(validate_update_url("https://dl.getinkling.dev/latest/manifest.json", false).is_ok());
    assert!(
        validate_update_url(
            "https://api.github.com/repos/getinkling/inkling/releases",
            false
        )
        .is_ok()
    );

    for insecure in [
        "http://dl.getinkling.dev/latest/manifest.json",
        "http://example.com/Inkling.dmg",
        "http://127.0.0.1:41930/manifest.json",
        "http://localhost:8080/update.dmg",
        "file:///etc/passwd",
        "ftp://dl.getinkling.dev/update.dmg",
        "https://user:pass@dl.getinkling.dev/latest/manifest.json",
    ] {
        assert!(
            matches!(
                validate_update_url(insecure, false),
                Err(UpdateError::InsecureUrl(_))
            ),
            "expected InsecureUrl for {insecure}"
        );
    }

    assert!(validate_update_url("http://127.0.0.1:41930/manifest.json", true).is_ok());
    assert!(validate_update_url("http://localhost:41930/manifest.json", true).is_ok());
    assert!(validate_update_url("http://[::1]:41930/manifest.json", true).is_ok());
    assert!(matches!(
        validate_update_url("http://evil.example.com/update.dmg", true),
        Err(UpdateError::InsecureUrl(_))
    ));
}

#[test]
fn nightly_channel_prefers_newer_stable_release_over_older_nightly() {
    let older_nightly = ReleaseInfo {
        version: "0.1.1-nightly.20261227.1".to_owned(),
        tag_name: "v0.1.1-nightly.20261227.1".to_owned(),
        published_at: None,
        notes: String::new(),
        asset_name: "Inkling-0.1.1-macos-aarch64.dmg".to_owned(),
        asset_url: "https://dl.getinkling.dev/nightly/Inkling-0.1.1-macos-aarch64.dmg".to_owned(),
        asset_size: 1024,
        expected_sha256: Some("a".repeat(64)),
    };
    let newer_stable = ReleaseInfo {
        version: "0.2.0".to_owned(),
        tag_name: "v0.2.0".to_owned(),
        published_at: None,
        notes: String::new(),
        asset_name: "Inkling-0.2.0-macos-aarch64.dmg".to_owned(),
        asset_url: "https://dl.getinkling.dev/v0.2.0/Inkling-0.2.0-macos-aarch64.dmg".to_owned(),
        asset_size: 2048,
        expected_sha256: Some("b".repeat(64)),
    };
    let chosen = pick_newer_release(Some(older_nightly.clone()), Some(newer_stable.clone()))
        .expect("chosen");
    assert_eq!(chosen.version, "0.2.0");

    let newer_nightly = ReleaseInfo {
        version: "0.2.1-nightly.1".to_owned(),
        ..older_nightly
    };
    let chosen_nightly =
        pick_newer_release(Some(newer_nightly), Some(newer_stable)).expect("chosen");
    assert_eq!(chosen_nightly.version, "0.2.1-nightly.1");
}
