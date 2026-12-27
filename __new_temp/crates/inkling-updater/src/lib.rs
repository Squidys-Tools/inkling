//! GitHub Releases scheduled auto-updater for Inkling desktop builds.

pub mod controller;
pub mod github;
pub mod model;
pub mod platform;

pub use controller::{DEFAULT_CHECK_INTERVAL, DEFAULT_GITHUB_REPO, UpdateController};
pub use github::{GithubAsset, GithubRelease, parse_release_version, select_best_update};
pub use model::{
    MAX_ASSET_BYTES, ReleaseInfo, UpdateChannel, UpdateError, UpdatePhase, UpdateState,
};
pub use platform::TargetPlatform;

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

    #[tokio::test]
    async fn checks_github_api_and_verifies_sha256_download() {
        let payload = b"fake-installer-binary-bytes";
        let expected_sha = hex_lower(&Sha256::digest(payload));

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let releases_json = format!(
            r#"[{{"tag_name":"v2.0.0","draft":false,"prerelease":false,"body":"New release","published_at":"2026-01-01T00:00:00Z","assets":[{{"name":"Inkling-2.0.0-x64.AppImage","browser_download_url":"http://{addr}/download","size":{},"digest":"sha256:{expected_sha}"}}]}}]"#,
            payload.len()
        );

        tokio::spawn(async move {
            for _ in 0..2 {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut buf = [0_u8; 1024];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    if req.starts_with("GET /download") {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            payload.len()
                        );
                        let _ = sock.write_all(header.as_bytes()).await;
                        let _ = sock.write_all(payload).await;
                    } else {
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            releases_json.len(),
                            releases_json
                        );
                        let _ = sock.write_all(resp.as_bytes()).await;
                    }
                }
            }
        });

        let dir = tempdir().expect("tempdir");
        let controller = UpdateController::with_endpoint(
            format!("http://{addr}"),
            "Squidys-Tools/inkling",
            "1.0.0".to_owned(),
            dir.path().to_path_buf(),
            TargetPlatform {
                os: "linux",
                arch: "x86_64",
            },
        );

        let checked = controller.check_now().await;
        assert!(matches!(checked.phase, UpdatePhase::Available { .. }));

        let staged = controller.download_available().await.expect("download");
        assert!(staged.exists());
        assert_eq!(std::fs::read(&staged).expect("read"), payload);
        assert!(matches!(
            controller.state().await.phase,
            UpdatePhase::Ready { .. }
        ));
    }
}
