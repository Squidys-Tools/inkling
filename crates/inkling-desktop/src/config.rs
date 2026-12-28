use inkling_updater::InstallTarget;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

/// Runtime configuration for the embedded desktop host.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopConfig {
    pub library_directory: PathBuf,
    pub bind_addr: SocketAddr,
    pub fast_workers: usize,
    pub heavy_workers: usize,
    pub update_check_interval: Duration,
    pub check_updates_on_start: bool,
    /// The installed copy updates replace; `None` for a build that can't update itself.
    pub install_target: Option<InstallTarget>,
}

impl DesktopConfig {
    #[must_use]
    pub fn for_library(library_directory: PathBuf) -> Self {
        Self {
            library_directory,
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            fast_workers: 3,
            heavy_workers: 1,
            update_check_interval: inkling_updater::DEFAULT_CHECK_INTERVAL,
            check_updates_on_start: true,
            install_target: None,
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tauri_conf_enforces_hardened_content_security_policy() {
        let raw = include_str!("../tauri.conf.json");
        let parsed: serde_json::Value = serde_json::from_str(raw).expect("valid tauri.conf.json");
        let csp = parsed["app"]["security"]["csp"]
            .as_str()
            .expect("security.csp string");
        for required in [
            "default-src 'self'",
            "object-src 'none'",
            "frame-ancestors 'none'",
            "base-uri 'self'",
            "form-action 'self'",
        ] {
            assert!(
                csp.contains(required),
                "missing required CSP directive `{required}` in `{csp}`"
            );
        }
        assert!(
            !csp.contains("'unsafe-eval'"),
            "CSP must never enable unsafe-eval"
        );
    }
}
