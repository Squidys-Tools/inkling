//! How an AI app starts inkling's MCP server, which the command line that ships beside
//! the app runs over standard input and output.

use serde_json::json;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// The program an AI app is told to run, and its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Launch {
    pub(super) command: PathBuf,
    pub(super) args: Vec<String>,
}

fn command_line(exe: &Path) -> PathBuf {
    exe.with_file_name(format!("inkling-command{}", std::env::consts::EXE_SUFFIX))
}

/// The `library` is named only when it is not the one inkling opens by itself.
fn launch(
    exe: &Path,
    appimage: Option<&Path>,
    appdir: Option<&Path>,
    library: Option<&Path>,
) -> Launch {
    let library = library.map(|dir| {
        let dir = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
        ["--library".to_owned(), dir.display().to_string()]
    });
    let mut args: Vec<String> = library.into_iter().flatten().collect();
    args.push("mcp".to_owned());
    // An AppImage's own files are only there while it runs, so the AI app starts the
    // image itself. `APPIMAGE` is handed down to whatever an image starts, hence `appdir`.
    let image = appimage.filter(|_| appdir.is_some_and(|dir| exe.starts_with(dir)));
    let command = if let Some(image) = image {
        args.insert(0, "--mcp".to_owned());
        image.to_path_buf()
    } else {
        command_line(exe)
    };
    Launch { command, args }
}

/// How to start the server for this copy of inkling.
pub(super) fn this_launch(library: Option<&Path>) -> Option<Launch> {
    let exe = std::env::current_exe().ok()?;
    let env_path = |name| std::env::var_os(name).map(PathBuf::from);
    Some(launch(
        &exe,
        env_path("APPIMAGE").as_deref(),
        env_path("APPDIR").as_deref(),
        library,
    ))
}

/// The settings to paste into an AI app.
pub(super) fn mcp_config(launch: &Launch) -> String {
    let Launch { command, args } = launch;
    let config = json!({ "mcpServers": { "inkling": { "command": command, "args": args } } });
    serde_json::to_string_pretty(&config).unwrap_or_default()
}

/// What `inkling-app --mcp` does: hands the rest of its arguments to the command line,
/// which takes over this process's input and output.
pub fn run_mcp_bridge(args: impl Iterator<Item = OsString>) -> ExitCode {
    let status = std::env::current_exe()
        .and_then(|exe| Command::new(command_line(&exe)).args(args).status());
    match status {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ai_app_is_told_to_run_what_will_still_be_there() {
        let exe = Path::new("/opt/inkling/inkling-app");
        let installed = launch(exe, None, None, None);
        assert_eq!(installed.command, command_line(exe));
        assert_eq!(installed.args, ["mcp"]);

        let image = Path::new("/home/me/inkling.AppImage");
        let mounted = Path::new("/tmp/.mount_abc/usr/bin/inkling-app");
        let mount = Path::new("/tmp/.mount_abc");
        let from_image = launch(mounted, Some(image), Some(mount), None);
        assert_eq!(from_image.command, image);
        assert_eq!(from_image.args, ["--mcp", "mcp"]);

        // Started from a terminal that is itself an AppImage.
        let theirs = launch(
            exe,
            Some(image),
            Some(mount),
            Some(Path::new("/srv/library")),
        );
        assert_eq!(theirs.command, command_line(exe));
        assert_eq!(theirs.args[0], "--library");
        assert_eq!(theirs.args[2], "mcp");
    }
}
