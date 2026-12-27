//! Tauri v2 native desktop host embedding Inkling's full Rust backend
//! (`ConnectRPC`, `/mcp`, `SeaORM`, multi-lane background jobs, and scheduled
//! GitHub Releases auto-updater) in-process with zero Node.js runtime.

pub mod bootstrap;
pub mod config;

pub use bootstrap::{DesktopBootstrapInfo, DesktopError, RunningDesktopHost};
pub use config::DesktopConfig;

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn embedded_desktop_host_serves_connectrpc_and_mcp_in_process() {
        let dir = tempdir().expect("tempdir");
        let mut cfg = DesktopConfig::for_library(dir.path().to_path_buf());
        cfg.check_updates_on_start = false;

        let host = RunningDesktopHost::start(cfg).await.expect("boot host");
        let client = reqwest::Client::new();

        // Verify DesktopService/GetUpdateState works live over loopback ConnectRPC.
        let update_resp = client
            .post(format!(
                "{}/dev.getinkling.v1.DesktopService/GetUpdateState",
                host.info.rpc_base_url
            ))
            .header("Content-Type", "application/json")
            .header(
                "Authorization",
                format!("Bearer {}", host.info.pairing_token),
            )
            .header("X-Inkling-Client", "desktop")
            .body("{}")
            .send()
            .await
            .expect("update rpc");
        assert!(update_resp.status().is_success());

        // Verify official rmcp /mcp endpoint is live on the exact same port.
        let mcp_resp = client
            .post(&host.info.mcp_http_url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .body(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"desktop-test","version":"1.0"}}}"#)
            .send()
            .await
            .expect("mcp init");
        assert!(mcp_resp.status().is_success());

        host.shutdown().await;
    }
}
