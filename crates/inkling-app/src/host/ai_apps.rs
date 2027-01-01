//! Adds inkling to the AI apps on this computer, and takes it out again.
//!
//! The settings files belong to those apps and hold the person's other servers and keys, so
//! a file that does not read as expected is left alone, and a write replaces it whole or not
//! at all.

use super::agent::Launch;
use inkling_app_state::state::{AiApp, BackendEvent};
use serde_json::{Map, Value, json};
use std::ffi::OsString;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};

/// The name inkling goes by in every app's list of servers.
const SERVER: &str = "inkling";

/// Where one app keeps its MCP servers.
enum Settings {
    /// An object of servers under `key`.
    Json { file: PathBuf, key: &'static str },
    /// A `[mcp_servers]` table.
    Toml { file: PathBuf },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Done,
    /// The app is not on this computer.
    Missing,
    /// Its settings could not be read, so nothing changed.
    Unreadable,
}

/// What connecting needs from the computer.
#[derive(Debug)]
pub(super) struct Connector {
    home: PathBuf,
    app_data: PathBuf,
    env: fn(&str) -> Option<OsString>,
    /// Where `claude` may be, beyond the folders on `PATH`.
    programs: Vec<PathBuf>,
    launch: Launch,
    /// Two presses in a row must not write one file at once.
    writing: Mutex<()>,
}

fn env_var(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty())
}

impl Connector {
    pub(super) fn for_this_computer(launch: Launch) -> Option<Self> {
        let home = PathBuf::from(env_var("HOME").or_else(|| env_var("USERPROFILE"))?);
        // An app opened from the dock has a short `PATH`.
        let programs = vec![
            home.join(".local").join("bin"),
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ];
        Some(Self {
            app_data: inkling_core::app_data_dir(std::env::consts::OS, env_var)?,
            home,
            env: env_var,
            programs,
            launch,
            writing: Mutex::new(()),
        })
    }

    fn folder(&self, variable: &str, otherwise: &str) -> PathBuf {
        (self.env)(variable).map_or_else(|| self.home.join(otherwise), PathBuf::from)
    }

    /// The Microsoft Store kind of install on Windows reads a redirected folder.
    fn claude_folder(&self) -> PathBuf {
        let packaged = (self.env)("LOCALAPPDATA")
            .map(|local| PathBuf::from(local).join("Packages"))
            .and_then(|packages| std::fs::read_dir(packages).ok())
            .and_then(|entries| {
                entries
                    .flatten()
                    .filter(|entry| entry.file_name().to_string_lossy().starts_with("Claude_"))
                    .map(|entry| entry.path().join("LocalCache/Roaming/Claude"))
                    .find(|folder| folder.is_dir())
            });
        packaged.unwrap_or_else(|| self.app_data.join("Claude"))
    }

    fn settings(&self, app: AiApp) -> Settings {
        let servers = |file| Settings::Json {
            file,
            key: "mcpServers",
        };
        match app {
            AiApp::Claude => servers(self.claude_folder().join("claude_desktop_config.json")),
            AiApp::ClaudeCode => servers(
                (self.env)("CLAUDE_CONFIG_DIR")
                    .map_or_else(|| self.home.clone(), PathBuf::from)
                    .join(".claude.json"),
            ),
            AiApp::Codex => Settings::Toml {
                file: self.folder("CODEX_HOME", ".codex").join("config.toml"),
            },
            AiApp::Grok => Settings::Toml {
                file: self.home.join(".grok/config.toml"),
            },
            AiApp::Antigravity => servers(self.home.join(".gemini/config/mcp_config.json")),
            AiApp::Cursor => servers(self.home.join(".cursor/mcp.json")),
            AiApp::VsCode => Settings::Json {
                file: self.app_data.join("Code/User/mcp.json"),
                key: "servers",
            },
            AiApp::LmStudio => servers(self.home.join(".lmstudio/mcp.json")),
        }
    }

    /// The apps that have inkling now. One whose settings do not read counts as not.
    pub(super) fn connected(&self) -> Vec<AiApp> {
        AiApp::ALL
            .into_iter()
            .filter(|app| has_server(&self.settings(*app)))
            .collect()
    }

    /// Adds inkling to `app` or takes it out, and says what happened.
    pub(super) fn set(&self, app: AiApp, on: bool) -> BackendEvent {
        let _turn = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let name = app.name();
        let mut command = None;
        let outcome = if app == AiApp::ClaudeCode {
            if self.run_claude_code(on) {
                Ok(Outcome::Done)
            } else {
                command = Some(self.claude_command(on));
                Ok(Outcome::Missing)
            }
        } else {
            self.edit(app, on)
        };
        let said = match outcome {
            Ok(Outcome::Done) if on => Ok(format!("Added to {name}. Restart it to see inkling.")),
            Ok(Outcome::Done) => Ok(format!("Removed from {name}. Restart it to finish.")),
            Ok(Outcome::Missing) if command.is_some() => Err(format!(
                "Couldn\u{2019}t run {name}. Copy the command and run it in a terminal."
            )),
            Ok(Outcome::Missing) => Err(format!("Couldn\u{2019}t find {name} on this computer.")),
            Ok(Outcome::Unreadable) => Err(format!(
                "Couldn\u{2019}t read {name}\u{2019}s settings, so nothing changed."
            )),
            Err(error) => {
                tracing::warn!(%error, app = app.key(), "an AI app's settings were not written");
                Err(format!("Couldn\u{2019}t change {name}. Try again."))
            }
        };
        BackendEvent::AiApps {
            connected: self.connected(),
            command,
            said: Some(said),
        }
    }

    fn edit(&self, app: AiApp, on: bool) -> io::Result<Outcome> {
        let settings = self.settings(app);
        let file = match &settings {
            Settings::Json { file, .. } | Settings::Toml { file } => file.clone(),
        };
        // The app's own folder says it is there. Antigravity's `config` may not exist yet.
        let there = if app == AiApp::Antigravity {
            self.home.join(".gemini").is_dir()
        } else {
            file.parent().is_some_and(Path::is_dir)
        };
        if on && !there {
            return Ok(Outcome::Missing);
        }
        let text = read(&file)?;
        if text.is_empty() && !on {
            return Ok(Outcome::Done);
        }
        let launch = on.then_some(&self.launch);
        let next = match settings {
            Settings::Json { key, .. } => next_json(&text, key, launch, app == AiApp::VsCode),
            Settings::Toml { .. } => next_toml(&text, launch),
        };
        let Some(next) = next else {
            return Ok(Outcome::Unreadable);
        };
        replace(&file, &next)?;
        Ok(Outcome::Done)
    }

    /// Claude Code's settings file is its own to write, so changes go through its command.
    fn run_claude_code(&self, on: bool) -> bool {
        // A `.cmd` shim would need a shell, which the paths cannot be passed through safely.
        let name = format!("claude{}", std::env::consts::EXE_SUFFIX);
        let path = (self.env)("PATH").unwrap_or_default();
        let Some(claude) = std::env::split_paths(&path)
            .chain(self.programs.iter().cloned())
            .map(|folder| folder.join(&name))
            .find(|file| file.is_file())
        else {
            return false;
        };
        let run = |args: Vec<OsString>| {
            Command::new(&claude)
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        };
        if on {
            // Adding over an entry is an error, and there is none to remove the first time.
            run(claude_args(&self.launch, false));
        }
        run(claude_args(&self.launch, on))
    }

    /// The command for the person to run themselves.
    fn claude_command(&self, on: bool) -> String {
        std::iter::once(OsString::from("claude"))
            .chain(claude_args(&self.launch, on))
            .map(|word| shell_word(&word.to_string_lossy()))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn claude_args(launch: &Launch, on: bool) -> Vec<OsString> {
    let verb = if on { "add" } else { "remove" };
    let mut args: Vec<OsString> = ["mcp", verb, "--scope", "user"].map(Into::into).into();
    if on {
        args.extend(["--transport", "stdio", SERVER, "--"].map(OsString::from));
        args.push(launch.command.clone().into());
        args.extend(launch.args.iter().map(OsString::from));
    } else {
        args.push(SERVER.into());
    }
    args
}

fn shell_word(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=".contains(c));
    if plain {
        word.to_owned()
    } else if cfg!(windows) {
        format!("\"{}\"", word.replace('"', "\\\""))
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

/// The file's text, without a byte order mark. A file that is not there is empty.
fn read(file: &Path) -> io::Result<String> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error),
    }
}

fn replace(file: &Path, text: &str) -> io::Result<()> {
    // Through a link, so that a settings file kept elsewhere stays where it is.
    let target = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    if let Some(folder) = target.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut name = target.clone().into_os_string();
    name.push(format!(".inkling-{}", std::process::id()));
    let next = PathBuf::from(name);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    // These files can hold keys: a new one is the person's alone.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options.open(&next).and_then(|mut out| {
        out.write_all(text.as_bytes())?;
        if let Ok(before) = std::fs::metadata(&target) {
            out.set_permissions(before.permissions())?;
        }
        out.sync_all()
    });
    let done = written.and_then(|()| std::fs::rename(&next, &target));
    if done.is_err() {
        let _ = std::fs::remove_file(&next);
    }
    done
}

fn has_server(settings: &Settings) -> bool {
    match settings {
        Settings::Json { file, key } => read(file)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .is_some_and(|all| {
                all.get(key)
                    .and_then(|servers| servers.get(SERVER))
                    .is_some()
            }),
        Settings::Toml { file } => read(file)
            .ok()
            .and_then(|text| text.parse::<toml_edit::DocumentMut>().ok())
            .is_some_and(|all| {
                all.get("mcp_servers")
                    .and_then(|servers| servers.get(SERVER))
                    .is_some()
            }),
    }
}

/// `text` with inkling put under `key`, or taken out. `None` when it does not read as settings.
fn next_json(text: &str, key: &str, launch: Option<&Launch>, typed: bool) -> Option<String> {
    let mut all: Map<String, Value> = if text.trim().is_empty() {
        Map::new()
    } else {
        serde_json::from_str(text).ok()?
    };
    let servers = all
        .entry(key)
        .or_insert_with(|| json!({}))
        .as_object_mut()?;
    if let Some(Launch { command, args }) = launch {
        let mut entry = json!({ "command": command, "args": args });
        if typed {
            entry["type"] = json!("stdio");
        }
        servers.insert(SERVER.to_owned(), entry);
    } else {
        servers.shift_remove(SERVER);
    }
    serde_json::to_string_pretty(&all)
        .ok()
        .map(|json| json + "\n")
}

/// As [`next_json`], keeping the file's comments and layout.
fn next_toml(text: &str, launch: Option<&Launch>) -> Option<String> {
    let mut all: toml_edit::DocumentMut = text.parse().ok()?;
    if !all.contains_key("mcp_servers") {
        let mut table = toml_edit::Table::new();
        table.set_implicit(true);
        all.insert("mcp_servers", toml_edit::Item::Table(table));
    }
    let servers = all.get_mut("mcp_servers")?.as_table_mut()?;
    if let Some(Launch { command, args }) = launch {
        let mut entry = toml_edit::Table::new();
        entry["command"] = toml_edit::value(command.to_string_lossy().into_owned());
        entry["args"] = toml_edit::value(args.iter().collect::<toml_edit::Array>());
        servers.insert(SERVER, toml_edit::Item::Table(entry));
    } else {
        servers.remove(SERVER);
    }
    Some(all.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connector(home: &Path) -> Connector {
        Connector {
            home: home.to_path_buf(),
            app_data: home.join("app-data"),
            env: |_| None,
            programs: Vec::new(),
            launch: Launch {
                command: PathBuf::from("/opt/inkling/inkling-command"),
                args: vec!["mcp".to_owned()],
            },
            writing: Mutex::new(()),
        }
    }

    fn said(event: BackendEvent) -> Result<String, String> {
        match event {
            BackendEvent::AiApps { said, .. } => said.expect("something said"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn connecting_keeps_what_the_app_already_had() {
        let home = tempfile::tempdir().expect("home");
        let cursor = home.path().join(".cursor/mcp.json");
        let codex = home.path().join(".codex/config.toml");
        for file in [&cursor, &codex] {
            std::fs::create_dir_all(file.parent().expect("folder")).expect("folder");
        }
        let theirs = r#"{"theme":"dark","mcpServers":{"other":{"command":"x"}}}"#;
        std::fs::write(&cursor, theirs).expect("cursor");
        let comment = "# my settings\nmodel = \"m\"\n\n[mcp_servers.other]\ncommand = \"x\"\n";
        std::fs::write(&codex, comment).expect("codex");
        let apps = connector(home.path());

        for app in [AiApp::Cursor, AiApp::Codex] {
            said(apps.set(app, true)).expect("added");
        }
        assert_eq!(apps.connected(), [AiApp::Codex, AiApp::Cursor]);
        let written = std::fs::read_to_string(&codex).expect("codex");
        assert!(written.starts_with(comment), "{written}");
        assert!(written.contains("[mcp_servers.inkling]"), "{written}");

        for app in [AiApp::Cursor, AiApp::Codex] {
            said(apps.set(app, false)).expect("removed");
        }
        assert_eq!(apps.connected(), []);
        assert_eq!(std::fs::read_to_string(&codex).expect("codex"), comment);
        let left: Value =
            serde_json::from_str(&std::fs::read_to_string(&cursor).expect("cursor")).expect("json");
        assert_eq!(left, serde_json::from_str::<Value>(theirs).expect("json"));
    }

    #[test]
    fn a_missing_app_or_unreadable_file_is_left_alone() {
        let home = tempfile::tempdir().expect("home");
        let apps = connector(home.path());
        assert!(said(apps.set(AiApp::LmStudio, true)).is_err());
        assert!(!home.path().join(".lmstudio").exists());

        let file = home.path().join(".cursor/mcp.json");
        std::fs::create_dir_all(file.parent().expect("folder")).expect("folder");
        std::fs::write(&file, "{ // mine\n}").expect("write");
        assert!(said(apps.set(AiApp::Cursor, true)).is_err());
        assert_eq!(
            std::fs::read_to_string(&file).expect("read"),
            "{ // mine\n}"
        );
    }

    #[test]
    fn claude_code_not_found_gives_the_command_to_run() {
        let home = tempfile::tempdir().expect("home");
        let apps = connector(home.path());
        let BackendEvent::AiApps { command, said, .. } = apps.set(AiApp::ClaudeCode, true) else {
            panic!("not about AI apps");
        };
        assert_eq!(
            command.as_deref(),
            Some(
                "claude mcp add --scope user --transport stdio inkling -- \
                 /opt/inkling/inkling-command mcp"
            )
        );
        assert!(said.expect("said").is_err());
    }
}
