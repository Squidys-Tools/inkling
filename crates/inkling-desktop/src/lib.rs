//! Native embedded desktop backend host for Inkling (`ConnectRPC`, `/mcp`, `SeaORM`,
//! multi-lane background jobs, and scheduled GitHub Releases auto-updater) running
//! in-process with zero Node.js runtime.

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

    #[tokio::test]
    async fn also_serves_the_first_free_receiver_port() {
        // Two ports the system has just handed out, one of them still held.
        let held = std::net::TcpListener::bind("127.0.0.1:0").expect("held");
        let freed = std::net::TcpListener::bind("127.0.0.1:0").expect("freed");
        let taken = held.local_addr().expect("addr").port();
        let open = freed.local_addr().expect("addr").port();
        drop(freed);

        let dir = tempdir().expect("tempdir");
        let mut cfg = DesktopConfig::for_library(dir.path().to_path_buf());
        cfg.check_updates_on_start = false;
        cfg.receiver_ports = vec![taken, open];
        let host = RunningDesktopHost::start(cfg.clone()).await.expect("boot");
        let receiver = host.receiver_addr.expect("a free receiver port");
        assert_eq!(receiver.port(), open);
        assert_ne!(host.bound_addr, receiver);
        for addr in [host.bound_addr, receiver] {
            tokio::net::TcpStream::connect(addr).await.expect("serving");
        }

        let second = tempdir().expect("tempdir");
        cfg.library_directory = second.path().to_path_buf();
        let other = RunningDesktopHost::start(cfg).await.expect("boot");
        assert_eq!(other.receiver_addr, None);

        other.shutdown().await;
        host.shutdown().await;
    }

    #[tokio::test]
    async fn open_watch_streams_do_not_hold_up_shutdown() {
        let dir = tempdir().expect("tempdir");
        let mut cfg = DesktopConfig::for_library(dir.path().to_path_buf());
        cfg.check_updates_on_start = false;
        let host = RunningDesktopHost::start(cfg).await.expect("boot host");
        let client = reqwest::Client::new();

        let mut open = Vec::new();
        for method in [
            "LibraryService/WatchChanges",
            "DesktopService/WatchUpdateState",
        ] {
            let stream = client
                .post(format!(
                    "{}/dev.getinkling.v1.{method}",
                    host.info.rpc_base_url
                ))
                .bearer_auth(&host.info.pairing_token)
                .header("Content-Type", "application/connect+json")
                .header("X-Inkling-Client", "desktop")
                // One Connect envelope holding `{}`.
                .body(b"\0\0\0\0\x02{}".to_vec())
                .send()
                .await
                .expect("watch");
            assert!(stream.status().is_success(), "{method}");
            open.push(stream);
        }

        tokio::time::timeout(std::time::Duration::from_secs(4), host.shutdown())
            .await
            .expect("shutdown with streams open");
    }

    /// Stands in for the real model: everything about baking means the same thing.
    struct Meanings;

    impl inkling_ai::Embedder for Meanings {
        fn model_id(&self) -> &'static str {
            "meanings"
        }

        fn dimensions(&self) -> usize {
            2
        }

        fn embed(&self, text: &str) -> Result<Vec<f32>, inkling_ai::AiError> {
            let baking = ["sourdough", "loaf", "bake", "baking", "bread"]
                .iter()
                .any(|word| text.to_lowercase().contains(word));
            Ok(if baking {
                vec![1.0, 0.0]
            } else {
                vec![0.0, 1.0]
            })
        }

        fn similarity_floor(&self) -> f32 {
            0.5
        }
    }

    #[tokio::test]
    async fn search_finds_a_new_note_by_meaning_without_shared_words() {
        let dir = tempdir().expect("tempdir");
        let mut cfg = DesktopConfig::for_library(dir.path().to_path_buf());
        cfg.check_updates_on_start = false;
        let host = RunningDesktopHost::start_with_embedder(cfg, std::sync::Arc::new(Meanings))
            .await
            .expect("boot host");
        let client = reqwest::Client::new();
        let call = async |method: &str, body: serde_json::Value| -> serde_json::Value {
            client
                .post(format!(
                    "{}/dev.getinkling.v1.LibraryService/{method}",
                    host.info.rpc_base_url
                ))
                .bearer_auth(&host.info.pairing_token)
                .json(&body)
                .send()
                .await
                .expect("rpc")
                .error_for_status()
                .expect("status")
                .json()
                .await
                .expect("json")
        };

        for (title, body) in [
            ("Starter", "Feed it daily, then make a crusty loaf."),
            ("Taxes", "Deductions for the home office."),
        ] {
            call(
                "CreateNote",
                serde_json::json!({ "title": title, "body": body }),
            )
            .await;
        }

        let search = |semantic: bool, instant: bool| {
            serde_json::json!({
                "query": "baking bread",
                "limit": 48,
                "semantic": semantic,
                "instant": instant,
            })
        };
        let mut found = serde_json::Value::Null;
        for _ in 0..200 {
            found = call("SearchItems", search(true, false)).await;
            if found["cards"].is_array() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let titles: Vec<&str> = found["cards"]
            .as_array()
            .expect("a match by meaning")
            .iter()
            .filter_map(|card| card["title"].as_str())
            .collect();
        assert_eq!(titles, ["Starter"]);

        // A Smart Space runs the same search each time it loads.
        let space = call(
            "CreateSpace",
            serde_json::json!({
                "name": "Kitchen",
                "kind": "SPACE_KIND_SMART",
                "query": { "text": "baking bread" },
            }),
        )
        .await;
        let shown = call(
            "ListCards",
            serde_json::json!({ "scope": { "spaceId": space["space"]["id"] }, "limit": 200 }),
        )
        .await;
        assert_eq!(shown["cards"][0]["title"], "Starter", "{shown}");

        // The text pass and keystrokes stay word-only.
        for (semantic, instant) in [(false, false), (true, true)] {
            let words = call("SearchItems", search(semantic, instant)).await;
            assert!(words["cards"].is_null(), "{words}");
        }

        host.shutdown().await;
    }
}
