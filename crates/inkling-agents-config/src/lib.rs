//! Safe, atomic MCP client configuration manager for local AI applications
//! (`claude`, `claude-code`, `codex`, `antigravity`, `grok`, `cursor`, `vscode`, `lmstudio`).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use thiserror::Error;

pub const SERVER_KEY: &str = "inkling";

#[derive(Debug, Error)]
pub enum AgentsConfigError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("config file is unreadable JSON: {0}")]
    UnreadableJson(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AiApp {
    Claude,
    ClaudeCode,
    Codex,
    Antigravity,
    Grok,
    Cursor,
    Vscode,
    Lmstudio,
}

impl AiApp {
    pub const ALL: [Self; 8] = [
        Self::Claude,
        Self::ClaudeCode,
        Self::Codex,
        Self::Antigravity,
        Self::Grok,
        Self::Cursor,
        Self::Vscode,
        Self::Lmstudio,
    ];

    /// Top-level JSON key holding MCP server definitions for this app.
    #[must_use]
    pub const fn servers_field(self) -> &'static str {
        match self {
            Self::Vscode => "servers",
            _ => "mcpServers",
        }
    }

    /// Relative path from the user's home directory to this app's MCP config file.
    #[must_use]
    pub const fn default_relative_path(self) -> &'static str {
        match self {
            Self::Claude => ".config/Claude/claude_desktop_config.json",
            Self::ClaudeCode => ".claude.json",
            Self::Codex => ".codex/mcp.json",
            Self::Antigravity => ".gemini/antigravity/mcp_config.json",
            Self::Grok => ".grok/mcp.json",
            Self::Cursor => ".cursor/mcp.json",
            Self::Vscode => ".vscode/mcp.json",
            Self::Lmstudio => ".lmstudio/mcp.json",
        }
    }

    #[must_use]
    pub fn config_path(self, home_dir: &Path) -> PathBuf {
        home_dir.join(self.default_relative_path())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AiConnectionOutcome {
    Added,
    Removed,
    Missing,
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentMcpTarget {
    /// Streamable HTTP endpoint (e.g. `http://127.0.0.1:41930/mcp`).
    pub http_url: Option<String>,
    /// Optional stdio command fallback (`inkling-command mcp`).
    pub command: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
}

impl AgentMcpTarget {
    #[must_use]
    pub fn to_server_entry(&self) -> Value {
        self.http_url.as_ref().map_or_else(
            || {
                json!({
                    "command": self.command,
                    "args": self.args,
                    "env": self.env,
                })
            },
            |url| {
                json!({
                    "type": "http",
                    "url": url,
                })
            },
        )
    }
}

fn merge_server_entry(existing: Option<Value>, target: &AgentMcpTarget) -> Value {
    let existing_env = existing.and_then(|val| match val {
        Value::Object(mut obj) => match obj.remove("env") {
            Some(Value::Object(env)) => Some(env),
            _ => None,
        },
        _ => None,
    });

    let mut entry = Map::with_capacity(4);
    if let Some(url) = &target.http_url {
        entry.insert("type".to_owned(), Value::String("http".to_owned()));
        entry.insert("url".to_owned(), Value::String(url.clone()));
        if let Some(prev_env) = existing_env
            && !prev_env.is_empty()
        {
            entry.insert("env".to_owned(), Value::Object(prev_env));
        }
    } else {
        entry.insert("command".to_owned(), Value::String(target.command.clone()));
        entry.insert(
            "args".to_owned(),
            Value::Array(target.args.iter().cloned().map(Value::String).collect()),
        );
        let mut merged_env = existing_env.unwrap_or_else(|| Map::with_capacity(target.env.len()));
        for (k, v) in &target.env {
            merged_env.insert(k.clone(), Value::String(v.clone()));
        }
        entry.insert("env".to_owned(), Value::Object(merged_env));
    }
    Value::Object(entry)
}

#[must_use]
fn normalize_trailing_newline(mut serialized: String) -> String {
    while serialized.ends_with('\n') {
        let _ = serialized.pop();
    }
    serialized.push('\n');
    serialized
}

#[must_use]
fn config_contents_changed(existing_raw: Option<&str>, next_raw: &str) -> bool {
    existing_raw != Some(next_raw)
}

/// Checks whether `app` currently has an `inkling` MCP entry configured under `home_dir`.
#[must_use]
pub fn is_connected(app: AiApp, home_dir: &Path) -> bool {
    let path = app.config_path(home_dir);
    let Ok(raw) = fs::read_to_string(&path) else {
        return false;
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    val.get(app.servers_field())
        .and_then(Value::as_object)
        .is_some_and(|map| map.contains_key(SERVER_KEY))
}

/// Returns every AI app currently connected to Inkling under `home_dir`.
#[must_use]
pub fn connected_apps(home_dir: &Path) -> Vec<AiApp> {
    AiApp::ALL
        .into_iter()
        .filter(|&app| is_connected(app, home_dir))
        .collect()
}

/// Atomically adds or removes Inkling's MCP entry in `app`'s JSON config.
///
/// Existing unrelated entries and existing `env` keys are preserved, output ends with
/// a single trailing newline, and unreadable/malformed JSON files are left untouched.
///
/// # Errors
/// Returns [`AgentsConfigError::Io`] on filesystem write failures.
pub fn set_app_connection(
    app: AiApp,
    home_dir: &Path,
    connected: bool,
    target: &AgentMcpTarget,
) -> Result<AiConnectionOutcome, AgentsConfigError> {
    let path = app.config_path(home_dir);
    let mut existing_raw = None;
    let mut root: Map<String, Value> = match fs::read_to_string(&path) {
        Ok(raw) => {
            let map = if raw.trim().is_empty() {
                Map::new()
            } else {
                match serde_json::from_str::<Value>(&raw) {
                    Ok(Value::Object(map)) => map,
                    _ => return Ok(AiConnectionOutcome::Unreadable),
                }
            };
            existing_raw = Some(raw);
            map
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            if !connected {
                return Ok(AiConnectionOutcome::Missing);
            }
            Map::new()
        }
        Err(err) => return Err(AgentsConfigError::Io(err)),
    };

    let field = app.servers_field();
    let outcome = if connected {
        if !root.contains_key(field) {
            root.insert(field.to_owned(), Value::Object(Map::new()));
        }
        let Some(servers) = root.get_mut(field).and_then(Value::as_object_mut) else {
            return Ok(AiConnectionOutcome::Unreadable);
        };
        if let Some(slot) = servers.get_mut(SERVER_KEY) {
            let previous = std::mem::replace(slot, Value::Null);
            *slot = merge_server_entry(Some(previous), target);
        } else {
            servers.insert(SERVER_KEY.to_owned(), merge_server_entry(None, target));
        }
        AiConnectionOutcome::Added
    } else {
        let Some(servers_val) = root.get_mut(field) else {
            return Ok(AiConnectionOutcome::Missing);
        };
        let Some(servers) = servers_val.as_object_mut() else {
            return Ok(AiConnectionOutcome::Unreadable);
        };
        if servers.remove(SERVER_KEY).is_none() {
            return Ok(AiConnectionOutcome::Missing);
        }
        AiConnectionOutcome::Removed
    };

    let normalized =
        normalize_trailing_newline(serde_json::to_string_pretty(&Value::Object(root))?);
    if !config_contents_changed(existing_raw.as_deref(), &normalized) {
        return Ok(outcome);
    }

    write_config_atomically(&path, &normalized)?;
    Ok(outcome)
}

fn write_config_atomically(path: &Path, contents: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.inkling-tmp");
    match fs::remove_file(&tmp) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(err),
    }

    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }

    let mut file = opts.open(&tmp)?;
    file.write_all(contents.as_bytes())?;
    file.sync_all()?;
    drop(file);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    }

    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn sample_target() -> AgentMcpTarget {
        AgentMcpTarget {
            http_url: Some("http://127.0.0.1:41930/mcp".to_owned()),
            command: "inkling-command".to_owned(),
            args: vec!["mcp".to_owned()],
            env: BTreeMap::new(),
        }
    }

    #[test]
    fn adds_detects_and_removes_mcp_config_atomically() {
        let home = tempdir().expect("home");
        let target = sample_target();

        let res = set_app_connection(AiApp::Cursor, home.path(), true, &target).expect("add");
        assert_eq!(res, AiConnectionOutcome::Added);
        assert!(is_connected(AiApp::Cursor, home.path()));
        assert_eq!(connected_apps(home.path()), vec![AiApp::Cursor]);

        let removed =
            set_app_connection(AiApp::Cursor, home.path(), false, &target).expect("remove");
        assert_eq!(removed, AiConnectionOutcome::Removed);
        assert!(!is_connected(AiApp::Cursor, home.path()));
    }

    #[test]
    fn skips_disk_rewrite_when_serialized_config_is_unchanged() {
        assert!(!config_contents_changed(Some("{}\n"), "{}\n"));
        assert!(config_contents_changed(None, "{}\n"));
        assert!(config_contents_changed(Some("{}"), "{}\n"));
        assert_eq!(normalize_trailing_newline("{}\n\n".to_owned()), "{}\n");

        let home = tempdir().expect("home");
        let target = sample_target();
        let path = AiApp::Cursor.config_path(home.path());
        assert_eq!(
            set_app_connection(AiApp::Cursor, home.path(), true, &target).expect("first add"),
            AiConnectionOutcome::Added
        );
        let first_bytes = fs::read_to_string(&path).expect("read first");

        assert_eq!(
            set_app_connection(AiApp::Cursor, home.path(), true, &target).expect("second add"),
            AiConnectionOutcome::Added
        );
        assert_eq!(fs::read_to_string(&path).expect("read second"), first_bytes);
        assert!(!path.with_extension("json.inkling-tmp").exists());
    }

    #[test]
    fn preserves_key_order_and_http_env_in_place_without_cloning_map() {
        let home = tempdir().expect("home");
        let path = AiApp::Vscode.config_path(home.path());
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(
            &path,
            r#"{"servers":{"inkling":{"command":"old","env":{"KEEP":"yes"}},"github":{"command":"gh-mcp"}}}"#,
        )
        .expect("seed");

        let target = sample_target();
        assert_eq!(
            set_app_connection(AiApp::Vscode, home.path(), true, &target).expect("update"),
            AiConnectionOutcome::Added
        );
        let first_raw = fs::read_to_string(&path).expect("read first");
        let parsed: Value = serde_json::from_str(&first_raw).expect("parse");
        let keys: Vec<&str> = parsed["servers"]
            .as_object()
            .expect("servers obj")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, vec!["inkling", "github"]);
        assert_eq!(parsed["servers"]["inkling"]["env"]["KEEP"], "yes");

        assert_eq!(
            set_app_connection(AiApp::Vscode, home.path(), true, &target).expect("idempotent"),
            AiConnectionOutcome::Added
        );
        assert_eq!(fs::read_to_string(&path).expect("read second"), first_raw);
    }

    #[test]
    fn preserves_unrelated_mcp_servers_and_single_trailing_newline() {
        let home = tempdir().expect("home");
        let path = AiApp::Cursor.config_path(home.path());
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(
            &path,
            r#"{"theme":"warm","mcpServers":{"github":{"command":"gh-mcp"},"postgres":{"url":"http://127.0.0.1:5432"}}}"#,
        )
        .expect("seed");

        let target = sample_target();
        assert_eq!(
            set_app_connection(AiApp::Cursor, home.path(), true, &target).expect("add"),
            AiConnectionOutcome::Added
        );
        let added_raw = fs::read_to_string(&path).expect("read added");
        assert!(added_raw.ends_with('\n') && !added_raw.ends_with("\n\n"));
        let added_json: Value = serde_json::from_str(&added_raw).expect("parse added");
        assert_eq!(added_json["theme"], "warm");
        assert_eq!(added_json["mcpServers"]["github"]["command"], "gh-mcp");
        assert_eq!(
            added_json["mcpServers"]["postgres"]["url"],
            "http://127.0.0.1:5432"
        );
        assert!(added_json["mcpServers"]["inkling"].is_object());

        assert_eq!(
            set_app_connection(AiApp::Cursor, home.path(), false, &target).expect("remove"),
            AiConnectionOutcome::Removed
        );
        let removed_raw = fs::read_to_string(&path).expect("read removed");
        assert!(removed_raw.ends_with('\n') && !removed_raw.ends_with("\n\n"));
        let removed_json: Value = serde_json::from_str(&removed_raw).expect("parse removed");
        assert_eq!(removed_json["theme"], "warm");
        assert_eq!(removed_json["mcpServers"]["github"]["command"], "gh-mcp");
        assert_eq!(
            removed_json["mcpServers"]["postgres"]["url"],
            "http://127.0.0.1:5432"
        );
        assert!(removed_json["mcpServers"].get("inkling").is_none());

        assert_eq!(
            set_app_connection(AiApp::Cursor, home.path(), false, &target).expect("second remove"),
            AiConnectionOutcome::Missing
        );
    }

    #[test]
    fn preserves_existing_inkling_env_and_unrelated_server_envs_across_toggles() {
        let home = tempdir().expect("home");
        let path = AiApp::Vscode.config_path(home.path());
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(
            &path,
            r#"{"servers":{"inkling":{"command":"old","env":{"CUSTOM_FLAG":"1","INKLING_PORT":"41930"}},"github":{"command":"gh-mcp","env":{"GITHUB_TOKEN":"keep-me"}}}}"#,
        )
        .expect("seed");

        let mut env = BTreeMap::new();
        env.insert("INKLING_PORT".to_owned(), "41931".to_owned());
        let stdio_target = AgentMcpTarget {
            http_url: None,
            command: "inkling-command".to_owned(),
            args: vec!["mcp".to_owned()],
            env,
        };

        assert_eq!(
            set_app_connection(AiApp::Vscode, home.path(), true, &stdio_target).expect("update"),
            AiConnectionOutcome::Added
        );
        let updated: Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("read")).expect("json");
        assert_eq!(updated["servers"]["inkling"]["command"], "inkling-command");
        assert_eq!(updated["servers"]["inkling"]["env"]["CUSTOM_FLAG"], "1");
        assert_eq!(
            updated["servers"]["inkling"]["env"]["INKLING_PORT"],
            "41931"
        );
        assert_eq!(
            updated["servers"]["github"]["env"]["GITHUB_TOKEN"],
            "keep-me"
        );

        assert_eq!(
            set_app_connection(AiApp::Vscode, home.path(), false, &stdio_target).expect("remove"),
            AiConnectionOutcome::Removed
        );
        let after_remove: Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("read")).expect("json");
        assert!(after_remove["servers"].get("inkling").is_none());
        assert_eq!(
            after_remove["servers"]["github"]["env"]["GITHUB_TOKEN"],
            "keep-me"
        );
    }

    #[test]
    fn refuses_to_overwrite_corrupt_json_files() {
        let home = tempdir().expect("home");
        let path = AiApp::ClaudeCode.config_path(home.path());
        fs::write(&path, "{ not valid json").expect("write corrupt");

        let res = set_app_connection(AiApp::ClaudeCode, home.path(), true, &sample_target())
            .expect("set");
        assert_eq!(res, AiConnectionOutcome::Unreadable);
        assert_eq!(fs::read_to_string(&path).expect("read"), "{ not valid json");
    }

    #[cfg(unix)]
    #[test]
    fn writes_mcp_config_atomically_with_owner_only_0600_permissions() {
        use std::os::unix::fs::PermissionsExt as _;

        let home = tempdir().expect("home");
        let target = sample_target();
        let path = AiApp::Cursor.config_path(home.path());

        assert_eq!(
            set_app_connection(AiApp::Cursor, home.path(), true, &target).expect("add"),
            AiConnectionOutcome::Added
        );
        let mode = fs::metadata(&path).expect("meta").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert!(!path.with_extension("json.inkling-tmp").exists());

        assert_eq!(
            set_app_connection(AiApp::Cursor, home.path(), false, &target).expect("remove"),
            AiConnectionOutcome::Removed
        );
        let mode_after = fs::metadata(&path)
            .expect("meta after")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode_after, 0o600);
    }
}
