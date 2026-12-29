//! Scheduled auto-updater for Inkling desktop builds backed by `dl.getinkling.dev`
//! `manifest.json` feeds with seamless GitHub Releases fallback.

pub mod controller;
pub mod github;
pub mod install;
pub mod model;
mod nsis;
pub mod platform;

pub use controller::{
    DEFAULT_CHECK_INTERVAL, DEFAULT_DL_BASE, DEFAULT_GITHUB_REPO, UpdateController,
    validate_update_url,
};
pub use github::{
    GithubAsset, GithubRelease, ManifestAsset, ReleaseManifest, parse_release_version,
    select_best_update, select_from_manifest, validate_asset_name, validate_manifest_sha256,
};
pub use install::InstallTarget;
pub use model::{
    MAX_ASSET_BYTES, ReleaseInfo, UpdateChannel, UpdateError, UpdatePhase, UpdateState,
};
pub use platform::{Package, TargetPlatform};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::hex_lower;
    use sha2::{Digest, Sha256};
    use tempfile::tempdir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn sample_releases() -> Vec<GithubRelease> {
        vec![
            GithubRelease {
                tag_name: "v1.3.0-nightly.1".to_owned(),
                draft: false,
                prerelease: true,
                body: Some("Nightly build".to_owned()),
                published_at: None,
                assets: vec![GithubAsset {
                    name: "Inkling-1.3.0-nightly.1-arm64.dmg".to_owned(),
                    browser_download_url: "https://example.com/nightly.dmg".to_owned(),
                    size: 1024,
                    digest: None,
                }],
            },
            GithubRelease {
                tag_name: "v1.2.0".to_owned(),
                draft: false,
                prerelease: false,
                body: Some("Stable 1.2.0".to_owned()),
                published_at: None,
                assets: vec![
                    GithubAsset {
                        name: "Inkling-1.2.0-arm64.dmg".to_owned(),
                        browser_download_url: "https://example.com/mac-arm64.dmg".to_owned(),
                        size: 2048,
                        digest: Some("sha256:abcdef".to_owned()),
                    },
                    GithubAsset {
                        name: "Inkling-1.2.0-x64.AppImage".to_owned(),
                        browser_download_url: "https://example.com/linux-x64.AppImage".to_owned(),
                        size: 2048,
                        digest: None,
                    },
                ],
            },
        ]
    }

    #[test]
    fn selects_stable_or_nightly_release_for_platform() {
        let mac_arm = TargetPlatform {
            os: "macos",
            arch: "aarch64",
            package: None,
        };
        let stable =
            select_best_update("1.1.0", UpdateChannel::Stable, mac_arm, &sample_releases())
                .expect("select stable")
                .expect("available");
        assert_eq!(stable.version, "1.2.0");
        assert_eq!(stable.asset_name, "Inkling-1.2.0-arm64.dmg");
        assert_eq!(stable.expected_sha256.as_deref(), Some("abcdef"));

        let nightly =
            select_best_update("1.1.0", UpdateChannel::Nightly, mac_arm, &sample_releases())
                .expect("select nightly")
                .expect("available");
        assert_eq!(nightly.version, "1.3.0-nightly.1");

        let up_to_date =
            select_best_update("1.2.0", UpdateChannel::Stable, mac_arm, &sample_releases())
                .expect("up to date");
        assert!(up_to_date.is_none());
    }

    #[test]
    fn parses_stable_and_nightly_manifests_and_routes_dl_urls() {
        let sha = "a".repeat(64);
        let stable_json = format!(
            r#"{{
                "version": "0.2.0",
                "tag": "v0.2.0",
                "channel": "stable",
                "published_at": "2026-04-01T00:00:00Z",
                "assets": {{
                    "inkling-0.2.0-macos-aarch64.tar.gz": {{
                        "sha256": "{sha}",
                        "size": 4096,
                        "url": "https://github.com/Squidys-Tools/inkling/releases/download/v0.2.0/inkling-0.2.0-macos-aarch64.tar.gz"
                    }}
                }}
            }}"#
        );
        let stable_manifest: ReleaseManifest =
            serde_json::from_str(&stable_json).expect("parse stable manifest");

        let mac_arm = TargetPlatform {
            os: "macos",
            arch: "aarch64",
            package: None,
        };
        let info = select_from_manifest(
            "0.1.0",
            UpdateChannel::Stable,
            mac_arm,
            &stable_manifest,
            DEFAULT_DL_BASE,
        )
        .expect("select")
        .expect("available");
        assert_eq!(info.version, "0.2.0");
        assert_eq!(info.tag_name, "v0.2.0");
        assert_eq!(
            info.asset_url,
            "https://dl.getinkling.dev/v0.2.0/inkling-0.2.0-macos-aarch64.tar.gz"
        );
        assert_eq!(info.expected_sha256.as_deref(), Some(sha.as_str()));

        let nightly_json = format!(
            r#"{{
                "version": "0.3.0-nightly.1",
                "tag": "nightly",
                "channel": "nightly",
                "published_at": "2026-04-02T00:00:00Z",
                "assets": {{
                    "Inkling-0.3.0-nightly.1-arm64.dmg": {{
                        "sha256": "{sha}",
                        "size": 8192,
                        "url": "https://github.com/Squidys-Tools/inkling/releases/download/nightly/Inkling-0.3.0-nightly.1-arm64.dmg"
                    }}
                }}
            }}"#
        );
        let nightly_manifest: ReleaseManifest =
            serde_json::from_str(&nightly_json).expect("parse nightly manifest");

        assert!(
            select_from_manifest(
                "0.1.0",
                UpdateChannel::Stable,
                mac_arm,
                &nightly_manifest,
                DEFAULT_DL_BASE,
            )
            .expect("stable ignores nightly")
            .is_none()
        );
        let nightly_info = select_from_manifest(
            "0.1.0",
            UpdateChannel::Nightly,
            mac_arm,
            &nightly_manifest,
            DEFAULT_DL_BASE,
        )
        .expect("select nightly")
        .expect("available");
        assert_eq!(
            nightly_info.asset_url,
            "https://dl.getinkling.dev/nightly/Inkling-0.3.0-nightly.1-arm64.dmg"
        );
    }

    #[tokio::test]
    async fn prefers_manifest_feed_and_falls_back_to_github_releases() {
        let payload = b"manifest-installer-bytes";
        let expected_sha = hex_lower(&Sha256::digest(payload));

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let manifest_json = format!(
            r#"{{"version":"2.1.0","tag":"v2.1.0","channel":"stable","published_at":"2026-04-01T00:00:00Z","assets":{{"Inkling-2.1.0-x64.AppImage":{{"sha256":"{expected_sha}","size":{},"url":"https://github.com/Squidys-Tools/inkling/releases/download/v2.1.0/Inkling-2.1.0-x64.AppImage"}}}}}}"#,
            payload.len()
        );
        let github_json = format!(
            r#"[{{"tag_name":"v2.0.0","draft":false,"prerelease":false,"body":"Fallback","published_at":"2026-03-01T00:00:00Z","assets":[{{"name":"Inkling-2.0.0-x64.AppImage","browser_download_url":"http://{addr}/gh-download","size":{},"digest":"sha256:{expected_sha}"}}]}}]"#,
            payload.len()
        );

        tokio::spawn(async move {
            for _ in 0..4 {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut buf = [0_u8; 1024];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    if req.starts_with("GET /latest/manifest.json") {
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            manifest_json.len(),
                            manifest_json
                        );
                        let _ = sock.write_all(resp.as_bytes()).await;
                    } else if req.starts_with("GET /nightly/manifest.json") {
                        let resp = "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                        let _ = sock.write_all(resp.as_bytes()).await;
                    } else {
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            github_json.len(),
                            github_json
                        );
                        let _ = sock.write_all(resp.as_bytes()).await;
                    }
                }
            }
        });

        let dir = tempdir().expect("tempdir");
        let controller = UpdateController::with_endpoints(
            format!("http://{addr}"),
            format!("http://{addr}"),
            "Squidys-Tools/inkling",
            "1.0.0".to_owned(),
            dir.path().to_path_buf(),
            TargetPlatform {
                os: "linux",
                arch: "x86_64",
                package: None,
            },
        );

        let stable = controller.check_now().await;
        match stable.phase {
            UpdatePhase::Available { release } => {
                assert_eq!(release.version, "2.1.0");
                assert_eq!(
                    release.asset_url,
                    format!("http://{addr}/v2.1.0/Inkling-2.1.0-x64.AppImage")
                );
            }
            other => panic!("expected Available from manifest, got {other:?}"),
        }

        // Switch to nightly where manifest returns 503 -> must fall back to GitHub API.
        controller.set_channel(UpdateChannel::Nightly).await;
        let fallback = controller.check_now().await;
        match fallback.phase {
            UpdatePhase::Available { release } => {
                assert_eq!(release.version, "2.0.0");
                assert_eq!(release.asset_url, format!("http://{addr}/gh-download"));
            }
            other => panic!("expected Available from GitHub fallback, got {other:?}"),
        }
    }

    /// Serves one release whose `AppImage` is `payload`, for as long as the test runs.
    async fn serve_release(version: &str, payload: &'static [u8]) -> std::net::SocketAddr {
        let sha = hex_lower(&Sha256::digest(payload));
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let releases_json = format!(
            r#"[{{"tag_name":"v{version}","draft":false,"prerelease":false,"body":"New release","published_at":"2026-01-01T00:00:00Z","assets":[{{"name":"Inkling-{version}-x64.AppImage","browser_download_url":"http://{addr}/download","size":{},"digest":"sha256:{sha}"}}]}}]"#,
            payload.len()
        );
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0_u8; 1024];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let body = if String::from_utf8_lossy(&buf[..n]).starts_with("GET /download") {
                    payload
                } else {
                    releases_json.as_bytes()
                };
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(header.as_bytes()).await;
                let _ = sock.write_all(body).await;
            }
        });
        addr
    }

    /// An updater for an `AppImage` in `dir` that holds the bytes `old`.
    fn appimage_updater(addr: std::net::SocketAddr, dir: &std::path::Path) -> UpdateController {
        let image = dir.join("Inkling.AppImage");
        std::fs::write(&image, b"old").expect("image");
        let mut controller = UpdateController::with_endpoint(
            format!("http://{addr}"),
            "getinkling/inkling",
            "1.0.0".to_owned(),
            dir.join(".updates"),
            TargetPlatform {
                os: "linux",
                arch: "x86_64",
                package: None,
            },
        );
        controller.set_install_target(Some(InstallTarget::AppImage(image)));
        controller
    }

    #[tokio::test]
    async fn downloads_verifies_and_installs_the_release_on_offer() {
        let dir = tempdir().expect("tempdir");
        let addr = serve_release("2.0.0", b"new").await;
        let controller = appimage_updater(addr, dir.path());
        let mut quit = controller.quit_requests();

        let checked = controller.check_now().await;
        assert!(matches!(checked.phase, UpdatePhase::Available { .. }));
        let staged = controller.download_available().await.expect("download");
        assert_eq!(std::fs::read(&staged).expect("read"), b"new");

        // Checking again keeps the download rather than offering it afresh.
        let again = controller.check_now().await;
        assert!(matches!(again.phase, UpdatePhase::Ready { .. }));

        // Only the version the person was shown is installed.
        controller.install("1.9.0").await;
        assert!(!*quit.borrow_and_update());

        let installed = controller.install("2.0.0").await;
        assert!(matches!(installed.phase, UpdatePhase::Installing { .. }));
        assert!(*quit.borrow_and_update());
        assert_eq!(
            std::fs::read(dir.path().join("Inkling.AppImage")).expect("image"),
            b"new"
        );
    }

    #[tokio::test]
    async fn refuses_a_download_that_changed_on_disk_and_stays_ready() {
        let dir = tempdir().expect("tempdir");
        let addr = serve_release("2.0.0", b"new").await;
        let controller = appimage_updater(addr, dir.path());
        controller.check_now().await;
        let staged = controller.download_available().await.expect("download");
        std::fs::write(&staged, b"tampered").expect("tamper");

        let state = controller.install("2.0.0").await;

        match state.phase {
            UpdatePhase::Ready { install_error, .. } => {
                assert!(install_error.expect("reason").contains("checksum"));
            }
            other => panic!("expected Ready, got {other:?}"),
        }
        assert!(!*controller.quit_requests().borrow());
        assert_eq!(
            std::fs::read(dir.path().join("Inkling.AppImage")).expect("image"),
            b"old"
        );
    }

    #[tokio::test]
    async fn automatic_updates_download_then_install_on_quit() {
        let dir = tempdir().expect("tempdir");
        let addr = serve_release("2.0.0", b"new").await;
        let controller = std::sync::Arc::new(appimage_updater(addr, dir.path()));
        let mut states = controller.subscribe();
        controller.check_now().await;

        // Off by default: nothing downloads, and quitting installs nothing.
        controller.start_automatic_download().await;
        controller.finish_on_exit().await;
        assert!(matches!(
            controller.state().await.phase,
            UpdatePhase::Available { .. }
        ));

        controller.set_automatic_updates(true).await;
        controller.start_automatic_download().await;
        states
            .wait_for(|state| matches!(state.phase, UpdatePhase::Ready { .. }))
            .await
            .expect("downloaded");
        controller.finish_on_exit().await;

        assert_eq!(
            std::fs::read(dir.path().join("Inkling.AppImage")).expect("image"),
            b"new"
        );
    }

    #[tokio::test]
    async fn a_build_that_cannot_replace_itself_downloads_nothing() {
        let dir = tempdir().expect("tempdir");
        let addr = serve_release("2.0.0", b"new").await;
        let mut controller = appimage_updater(addr, dir.path());
        controller.set_install_target(None);
        controller.check_now().await;

        assert!(matches!(
            controller.download_available().await,
            Err(UpdateError::CannotSelfUpdate)
        ));
        assert!(
            !dir.path()
                .join(".updates/Inkling-2.0.0-x64.AppImage")
                .exists()
        );
    }

    #[tokio::test]
    async fn an_install_that_did_not_apply_is_reported_until_it_does() {
        let dir = tempdir().expect("tempdir");
        let addr = serve_release("2.0.0", b"new").await;
        let path = dir.path().join("updates.json");
        let controller = appimage_updater(addr, dir.path()).with_preferences(path.clone());
        controller.check_now().await;
        controller.download_available().await.expect("download");
        controller.install("2.0.0").await;

        let missed_by = async |running: &str| {
            UpdateController::new(running, dir.path().to_path_buf())
                .with_preferences(path.clone())
                .state()
                .await
                .missed_install
        };

        assert_eq!(missed_by("1.0.0").await.as_deref(), Some("2.0.0"));
        assert_eq!(missed_by("2.0.0").await, None);
    }

    #[tokio::test]
    async fn a_download_that_has_gone_quiet_can_be_cancelled() {
        let dir = tempdir().expect("tempdir");
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let releases_json = format!(
            r#"[{{"tag_name":"v2.0.0","draft":false,"prerelease":false,"assets":[{{"name":"Inkling-2.0.0-x64.AppImage","browser_download_url":"http://{addr}/download","size":100,"digest":"sha256:{}"}}]}}]"#,
            "a".repeat(64)
        );
        tokio::spawn(async move {
            let mut stalled = Vec::new();
            while let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0_u8; 1024];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let download = String::from_utf8_lossy(&buf[..n]).starts_with("GET /download");
                let (length, body) = if download {
                    (100, "a")
                } else {
                    (releases_json.len(), releases_json.as_str())
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
                );
                let _ = sock.write_all(resp.as_bytes()).await;
                if download {
                    stalled.push(sock);
                }
            }
        });
        let controller = std::sync::Arc::new(appimage_updater(addr, dir.path()));
        let mut states = controller.subscribe();
        controller.check_now().await;

        let downloading = std::sync::Arc::clone(&controller);
        let download = tokio::spawn(async move { downloading.download_available().await });
        states
            .wait_for(|state| matches!(state.phase, UpdatePhase::Downloading { .. }))
            .await
            .expect("started");
        controller.cancel_download().await;
        let outcome = tokio::time::timeout(std::time::Duration::from_secs(5), download)
            .await
            .expect("cancel did not wait for the server")
            .expect("task");

        assert!(matches!(outcome, Err(UpdateError::Cancelled)));
        assert!(matches!(
            controller.state().await.phase,
            UpdatePhase::Available { .. }
        ));
        assert!(
            !dir.path()
                .join(".updates/Inkling-2.0.0-x64.AppImage")
                .exists()
        );
    }

    #[tokio::test]
    async fn automatic_updates_choice_survives_a_restart() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("updates.json");
        let controller =
            UpdateController::new("1.0.0", dir.path().to_path_buf()).with_preferences(path.clone());
        controller.set_automatic_updates(true).await;

        let reopened = UpdateController::new("1.0.0", dir.path().to_path_buf())
            .with_preferences(path)
            .state()
            .await;

        assert!(reopened.automatic_updates);
    }

    #[tokio::test]
    async fn short_circuits_manifest_parsing_on_matching_etag_304() {
        let sha = "b".repeat(64);
        let manifest_json = format!(
            r#"{{"version":"2.5.0","tag":"v2.5.0","channel":"stable","published_at":"2026-05-01T00:00:00Z","assets":{{"Inkling-2.5.0-x64.AppImage":{{"sha256":"{sha}","size":4096,"url":"https://github.com/getinkling/inkling/releases/download/v2.5.0/Inkling-2.5.0-x64.AppImage"}}}}}}"#
        );

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            for idx in 0..2 {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut buf = [0_u8; 1024];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
                    let resp = if idx == 0 {
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nETag: \"v2.5.0\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            manifest_json.len(),
                            manifest_json
                        )
                    } else if req.contains("if-none-match: \"v2.5.0\"") {
                        "HTTP/1.1 304 Not Modified\r\nETag: \"v2.5.0\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned()
                    } else {
                        "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned()
                    };
                    let _ = sock.write_all(resp.as_bytes()).await;
                }
            }
        });

        let dir = tempdir().expect("tempdir");
        let controller = UpdateController::with_endpoints(
            format!("http://{addr}"),
            format!("http://{addr}"),
            "getinkling/inkling",
            "1.0.0".to_owned(),
            dir.path().to_path_buf(),
            TargetPlatform {
                os: "linux",
                arch: "x86_64",
                package: None,
            },
        );

        let first = controller.check_now().await;
        match first.phase {
            UpdatePhase::Available { release } => assert_eq!(release.version, "2.5.0"),
            other => panic!("expected Available on first check, got {other:?}"),
        }

        let second = controller.check_now().await;
        match second.phase {
            UpdatePhase::Available { release } => assert_eq!(release.version, "2.5.0"),
            other => panic!("expected cached Available on 304 check, got {other:?}"),
        }
    }

    #[test]
    fn rejects_manifests_with_missing_sha256_or_path_traversing_asset_names() {
        let mac_arm = TargetPlatform {
            os: "macos",
            arch: "aarch64",
            package: None,
        };
        let valid_sha = "b".repeat(64);

        let missing_sha: ReleaseManifest = serde_json::from_str(
            r#"{
                "version": "0.5.0",
                "tag": "v0.5.0",
                "channel": "stable",
                "published_at": null,
                "assets": {
                    "Inkling-0.5.0-arm64.dmg": {
                        "sha256": "",
                        "size": 1024,
                        "url": "https://dl.getinkling.dev/v0.5.0/Inkling-0.5.0-arm64.dmg"
                    }
                }
            }"#,
        )
        .expect("parse");
        assert!(matches!(
            select_from_manifest(
                "0.1.0",
                UpdateChannel::Stable,
                mac_arm,
                &missing_sha,
                DEFAULT_DL_BASE
            ),
            Err(UpdateError::InvalidManifest(_))
        ));

        assert!(matches!(
            validate_manifest_sha256("deadbeef"),
            Err(UpdateError::InvalidManifest(_))
        ));

        for bad_name in [
            "../evil-arm64.dmg",
            "../../etc/passwd",
            "sub/Inkling-arm64.dmg",
            r"sub\Inkling-arm64.dmg",
            ".hidden-arm64.dmg",
            "Inkling\0arm64.dmg",
            "C:Inkling-arm64.dmg",
        ] {
            assert!(
                matches!(
                    validate_asset_name(bad_name),
                    Err(UpdateError::InvalidManifest(_))
                ),
                "expected InvalidManifest for {bad_name:?}"
            );
            let mut assets = std::collections::HashMap::new();
            assets.insert(
                bad_name.to_owned(),
                ManifestAsset {
                    sha256: valid_sha.clone(),
                    size: 1024,
                    url: "https://dl.getinkling.dev/v0.5.0/evil.dmg".to_owned(),
                },
            );
            let hostile = ReleaseManifest {
                version: "0.5.0".to_owned(),
                tag: "v0.5.0".to_owned(),
                channel: "stable".to_owned(),
                published_at: None,
                assets,
            };
            assert!(
                matches!(
                    select_from_manifest(
                        "0.1.0",
                        UpdateChannel::Stable,
                        mac_arm,
                        &hostile,
                        DEFAULT_DL_BASE
                    ),
                    Err(UpdateError::InvalidManifest(_))
                ),
                "manifest with {bad_name:?} must be rejected"
            );
        }
    }
}
