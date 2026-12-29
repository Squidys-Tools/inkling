use super::sanitize::*;
use super::server::{SETTING_AGENT_READ, SETTING_AGENT_SAVE};
use super::*;
use crate::params::*;
use inkling_ai::Embedder;
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_protocol::rpc::CreateNoteInput;
use rmcp::handler::server::wrapper::Parameters;
use serde_json::Value;
use std::sync::Arc;

fn no_model() -> Arc<dyn Embedder> {
    Arc::new(inkling_ai::NomicEmbedder::new(std::path::Path::new(
        "missing",
    )))
}
use tempfile::tempdir;

#[test]
fn serializes_mcp_responses_directly_with_expected_camel_case_keys() {
    let search_json = serialize_tool_json(&McpSearchResponse {
        items: vec![McpCardSummary {
            id: "it-1",
            kind: "note",
            title: Some("Hello"),
            url: None,
            excerpt: Some("World"),
            saved_at: 1234,
        }],
    })
    .expect("serialize search");
    let parsed: Value = serde_json::from_str(&search_json).expect("parse");
    assert_eq!(parsed["items"][0]["id"], "it-1");
    assert_eq!(parsed["items"][0]["savedAt"], 1234);

    let spaces_json = serialize_tool_json(&McpSpacesResponse {
        spaces: vec![McpSpaceSummary {
            id: "sp-1",
            name: "Inbox",
            smart: true,
            item_count: Some(7),
        }],
    })
    .expect("serialize spaces");
    let parsed_spaces: Value = serde_json::from_str(&spaces_json).expect("parse spaces");
    assert_eq!(parsed_spaces["spaces"][0]["itemCount"], 7);
    assert_eq!(parsed_spaces["spaces"][0]["smart"], Value::Bool(true));
}

#[test]
fn slices_item_body_without_allocating_and_borrows_card_summaries() {
    let text = "Hello 🦀 world 日本語";
    let (page0, off0, total0, next0) = slice_utf8_char_page(text, 0, 7);
    assert_eq!(page0, "Hello 🦀");
    assert_eq!(off0, 0);
    assert_eq!(total0, 17);
    assert_eq!(next0, Some(7));

    let (page1, off1, total1, next1) = slice_utf8_char_page(text, 14, 10);
    assert_eq!(page1, "日本語");
    assert_eq!(off1, 14);
    assert_eq!(total1, 17);
    assert_eq!(next1, None);

    let (past_end, off2, total2, next2) = slice_utf8_char_page(text, 100, 10);
    assert_eq!(past_end, "");
    assert_eq!(off2, 17);
    assert_eq!(total2, 17);
    assert_eq!(next2, None);
}

#[test]
fn clamps_tool_limits_between_one_and_hundred() {
    assert_eq!(clamp_tool_limit(None), 20);
    assert_eq!(clamp_tool_limit(Some(0)), 1);
    assert_eq!(clamp_tool_limit(Some(1)), 1);
    assert_eq!(clamp_tool_limit(Some(45)), 45);
    assert_eq!(clamp_tool_limit(Some(500)), 100);
}

#[tokio::test]
async fn search_returns_empty_for_whitespace_query_and_clamps_oversized_limit() {
    let dir = tempdir().expect("tempdir");
    let paths = Arc::new(LibraryPaths::new(dir.path().to_path_buf()));
    paths.ensure_dirs().expect("dirs");
    let db = Arc::new(LibraryDb::open_in_memory().await.expect("db"));
    db.set_setting(SETTING_AGENT_READ, "true")
        .await
        .expect("enable read");
    let _ = db
        .create_note(CreateNoteInput {
            title: Some("Rust Architecture".to_owned()),
            body: "MCP tool handlers with clamped limits".to_owned(),
            metadata: None,
            sample: Some(false),
        })
        .await
        .expect("note");

    let server = InklingMcpServer::new(Arc::clone(&db), paths, no_model());

    let blank = server
        .search(Parameters(SearchParams {
            query: "   \t\n ".to_owned(),
            limit: Some(0),
            narrow: Narrow::default(),
        }))
        .await
        .expect("blank search");
    let blank_json: serde_json::Value = serde_json::from_str(&blank).expect("json");
    assert_eq!(
        blank_json["items"].as_array().expect("items array").len(),
        0
    );

    let found = server
        .search(Parameters(SearchParams {
            query: "Rust".to_owned(),
            limit: Some(999),
            narrow: Narrow::default(),
        }))
        .await
        .expect("valid search");
    let found_json: serde_json::Value = serde_json::from_str(&found).expect("json");
    assert_eq!(
        found_json["items"].as_array().expect("items array").len(),
        1
    );
}

#[tokio::test]
async fn enforces_agent_read_and_save_gates_independently_across_tools() {
    let dir = tempdir().expect("tempdir");
    let paths = Arc::new(LibraryPaths::new(dir.path().to_path_buf()));
    paths.ensure_dirs().expect("dirs");
    let db = Arc::new(LibraryDb::open_in_memory().await.expect("db"));
    let server = InklingMcpServer::new(Arc::clone(&db), paths, no_model());

    // Both gates are off by default.
    let read_err = server.list_spaces().await.expect_err("read denied");
    assert!(format!("{read_err:?}").contains("access is turned off"));
    let save_err = server
        .save_note(Parameters(SaveNoteParams {
            title: Some("Blocked".to_owned()),
            text: "must fail".to_owned(),
        }))
        .await
        .expect_err("save denied");
    assert!(format!("{save_err:?}").contains("access is turned off"));

    // Enable read only (including trimmed/case-insensitive setting values): reads work, saves stay blocked.
    db.set_setting(SETTING_AGENT_READ, " TRUE ")
        .await
        .expect("enable read");
    assert!(server.list_spaces().await.is_ok());
    assert!(
        server
            .list(Parameters(ListParams {
                cursor: None,
                limit: Some(10),
                narrow: Narrow::default(),
            }))
            .await
            .is_ok()
    );
    assert!(
        server
            .save_link(Parameters(SaveLinkParams {
                url: "https://example.com".to_owned(),
                title: None,
            }))
            .await
            .is_err()
    );
    assert!(
        server
            .save_quote(Parameters(SaveQuoteParams {
                text: "Quote".to_owned(),
                attribution: None,
                url: None,
            }))
            .await
            .is_err()
    );

    // Flip to save only: saves succeed, reads are blocked.
    db.set_setting(SETTING_AGENT_READ, "false")
        .await
        .expect("disable read");
    db.set_setting(SETTING_AGENT_SAVE, "1")
        .await
        .expect("enable save");
    assert!(server.list_spaces().await.is_err());
    assert!(
        server
            .get_item(Parameters(GetItemParams {
                id: "any".to_owned(),
                text_offset: None,
            }))
            .await
            .is_err()
    );
    assert!(
        server
            .save_note(Parameters(SaveNoteParams {
                title: Some("Allowed".to_owned()),
                text: "saved cleanly".to_owned(),
            }))
            .await
            .is_ok()
    );
}

#[test]
fn enforces_per_tool_input_byte_caps() {
    assert!(validate_tool_input_bytes("query", "rust", MAX_MCP_QUERY_BYTES).is_ok());
    assert!(
        validate_tool_input_bytes(
            "query",
            &"q".repeat(MAX_MCP_QUERY_BYTES),
            MAX_MCP_QUERY_BYTES
        )
        .is_ok()
    );
    assert!(
        validate_tool_input_bytes(
            "query",
            &"q".repeat(MAX_MCP_QUERY_BYTES + 1),
            MAX_MCP_QUERY_BYTES
        )
        .is_err()
    );
    assert!(
        validate_tool_input_bytes(
            "text",
            &"x".repeat(MAX_MCP_TEXT_BYTES + 1),
            MAX_MCP_TEXT_BYTES
        )
        .is_err()
    );
    assert!(
        validate_tool_input_bytes("id", &"i".repeat(MAX_MCP_ID_BYTES + 1), MAX_MCP_ID_BYTES)
            .is_err()
    );
}

#[test]
fn sanitizes_internal_filesystem_paths_from_mcp_errors() {
    let unix_err = sanitize_mcp_error_message(
        "failed to open /Users/alice/Library/ApplicationSupport/Inkling/library.sqlite: permission denied",
    );
    assert!(!unix_err.contains("/Users/alice"));
    assert!(!unix_err.contains("library.sqlite"));
    assert!(unix_err.contains("<redacted-path>"));

    let linux_err = sanitize_mcp_error_message(
        "i/o error at '/home/bob/.local/share/inkling/assets/items/1/a.png'",
    );
    assert!(!linux_err.contains("/home/bob"));
    assert!(linux_err.contains("<redacted-path>"));

    let win_err =
        sanitize_mcp_error_message(r"cannot read C:\Users\bob\AppData\Roaming\Inkling\secret.bin");
    assert!(!win_err.contains("AppData"));
    assert!(win_err.contains("<redacted-path>"));

    let unc_err = sanitize_mcp_error_message(r"denied \\fileserver\private\vault.db");
    assert!(!unc_err.contains("fileserver"));
    assert!(unc_err.contains("<redacted-path>"));

    // Normal user-facing validation errors without paths stay clear and intact.
    assert_eq!(
        sanitize_mcp_error_message("item not found"),
        "item not found"
    );
}
