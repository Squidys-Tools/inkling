//! `inkling triage`: finds out what is wrong with this computer's inkling, with the user's own
//! coding agent. It writes a folder outside the library with a guide, the logs and a check of
//! the library in counts, says what the agent will read, asks, and hands over the terminal.
//! It never opens the library to write, and sends nothing itself.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::io::{self, BufRead as _, IsTerminal as _, Write as _};
use std::path::{Path, PathBuf};

use clap::Args;
use inkling_core::LibraryPaths;
use inkling_db::{LibraryCheck, check_library};

const PLAYBOOK: &str = include_str!("triage_playbook.md");
const PROMPT: &str = "Read PLAYBOOK.md in this folder and follow it.";

#[derive(Debug, Args)]
pub(crate) struct TriageArgs {
    /// The coding agent to use: claude, codex or antigravity. Asks when there are several.
    #[arg(long)]
    agent: Option<String>,
    /// A model for the agent. Its own default otherwise.
    #[arg(long)]
    model: Option<String>,
}

/// A coding agent the user may have: their own install, on their own account.
struct Agent {
    id: &'static str,
    label: &'static str,
    command: &'static str,
    /// What comes before the first message.
    flags: &'static [&'static str],
}

const AGENTS: [Agent; 3] = [
    Agent {
        id: "claude",
        label: "Claude Code",
        command: "claude",
        flags: &[],
    },
    Agent {
        id: "codex",
        label: "Codex",
        command: "codex",
        flags: &[],
    },
    Agent {
        id: "antigravity",
        label: "Antigravity",
        command: "agy",
        flags: &["--prompt-interactive"],
    },
];

pub(crate) async fn triage(
    paths: &LibraryPaths,
    args: TriageArgs,
) -> Result<(), Box<dyn std::error::Error>> {
    let wanted = match &args.agent {
        Some(id) => Some(AGENTS.iter().find(|agent| agent.id == id).ok_or_else(|| {
            format!("there is no agent called \"{id}\": claude, codex or antigravity")
        })?),
        None => None,
    };
    if args
        .model
        .as_deref()
        .is_some_and(|model| !is_model_name(model))
    {
        return Err("that is not a model name".into());
    }
    let mut out = io::stdout();
    writeln!(out, "Checking inkling on this computer…")?;
    if !paths.root().is_dir() {
        writeln!(
            out,
            "There is no library in {}, so this looks at the rest.\n\
             Pass --library if yours is somewhere else.",
            paths.root().display()
        )?;
    }
    let folder = write_session(paths, &std::env::temp_dir()).await?;
    let by_hand = format!(
        "To do it by hand, start any coding agent in this folder and tell it:\n  {PROMPT}\n\n  {}",
        folder.display()
    );

    let search = std::env::var_os("PATH").unwrap_or_default();
    let installed: Vec<(&Agent, PathBuf)> = AGENTS
        .iter()
        .filter_map(|agent| Some((agent, find_command(agent.command, &search)?)))
        .collect();
    if let Some(wanted) = wanted
        && !installed.iter().any(|(agent, _)| agent.id == wanted.id)
    {
        return Err(format!("{} is not installed.\n\n{by_hand}", wanted.label).into());
    }
    if installed.is_empty() {
        writeln!(
            out,
            "\nNo coding agent was found (Claude Code, Codex, Antigravity).\n{by_hand}"
        )?;
        return Ok(());
    }

    writeln!(
        out,
        "\nYour own coding agent will now look into it, on your own account.\n\n  \
         - It reads inkling's log and the check just made. The check is only counts. The log records \
         errors, which can name a file or a link, so look through it first if that matters.\n  \
         - What it reads goes to its provider, as in any other conversation with it.\n  \
         - It is told never to open your library, and to ask before it changes anything.\n  \
         - Nothing is posted anywhere until you have read it and said yes.\n"
    )?;
    let asked = io::stdin().is_terminal() && io::stdout().is_terminal();
    let chosen = match wanted {
        Some(wanted) => installed.iter().find(|(agent, _)| agent.id == wanted.id),
        None if asked => choose(&installed)?,
        None => {
            let first = installed[0].0.id;
            writeln!(
                out,
                "There is no terminal to ask in. Add --agent {first} to start it.\n{by_hand}"
            )?;
            return Ok(());
        }
    };
    let Some((agent, path)) = chosen else {
        return Ok(());
    };

    // Ctrl+C belongs to the agent while it runs.
    tokio::spawn(async { while tokio::signal::ctrl_c().await.is_ok() {} });
    let mut command = tokio::process::Command::new(path);
    if let Some(model) = &args.model {
        command.args(["--model", model]);
    }
    let status = command
        .args(agent.flags)
        .arg(PROMPT)
        .current_dir(&folder)
        // The agent must not take this command's settings as its own.
        .env_remove("INKLING_LIBRARY_DIR")
        .status()
        .await?;
    if !status.success() {
        return Err(format!("{} stopped early.\n{by_hand}", agent.label).into());
    }
    Ok(())
}

/// Which of `installed` to start, asked in the terminal. `None` when the person ends the input.
fn choose<'a>(
    installed: &'a [(&'a Agent, PathBuf)],
) -> io::Result<Option<&'a (&'a Agent, PathBuf)>> {
    let mut out = io::stdout();
    let mut lines = io::stdin().lock().lines();
    if let [only] = installed {
        write!(
            out,
            "Press Enter to start {}, or Ctrl+C to stop. ",
            only.0.label
        )?;
        out.flush()?;
        return Ok(lines.next().transpose()?.map(|_| only));
    }
    writeln!(out, "Which one should look into it?")?;
    for (number, (agent, _)) in (1..).zip(installed) {
        writeln!(out, "  {number}. {}", agent.label)?;
    }
    loop {
        write!(out, "> ")?;
        out.flush()?;
        let Some(answer) = lines.next().transpose()? else {
            return Ok(None);
        };
        let answer = answer.trim().to_ascii_lowercase();
        let chosen = (1..)
            .zip(installed)
            .find(|(number, (agent, _))| answer == number.to_string() || answer == agent.id);
        if let Some((_, chosen)) = chosen {
            return Ok(Some(chosen));
        }
    }
}

/// Where `command` is in the folders of `search`, a `PATH`.
fn find_command(command: &str, search: &OsStr) -> Option<PathBuf> {
    let endings: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    std::env::split_paths(search)
        .filter(|folder| !folder.as_os_str().is_empty())
        .flat_map(|folder| {
            endings
                .iter()
                .map(move |ending| folder.join(format!("{command}{ending}")))
        })
        .find(|path| is_runnable(path))
}

fn is_runnable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

fn is_model_name(value: &str) -> bool {
    (1..=100).contains(&value.len())
        && !value.starts_with('-')
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_.:/@[]-".contains(c))
}

/// Writes the folder an agent works in: the guide, facts about this computer and copies of the
/// logs. It is a new private folder in `parent`, outside the library, so an agent that may read
/// its own folder still cannot read the library.
async fn write_session(paths: &LibraryPaths, parent: &Path) -> io::Result<PathBuf> {
    let folder = parent.join(format!("inkling-triage-{}", inkling_core::new_id()));
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&folder)?;
    builder.create(folder.join("logs"))?;

    let logs = paths.logs_dir();
    let mut copied: Vec<String> = std::fs::read_dir(&logs)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with("inkling.log"))
        .filter(|name| std::fs::copy(logs.join(name), folder.join("logs").join(name)).is_ok())
        .collect();
    copied.sort();

    std::fs::write(folder.join("PLAYBOOK.md"), PLAYBOOK)?;
    let check = match paths.database() {
        database if database.is_file() => Some(check_library(&database).await),
        _ => None,
    };
    std::fs::write(folder.join("context.md"), describe(paths, &copied, check))?;
    Ok(folder)
}

/// What the guide needs to know of this computer. Apart from the folders at the end, it can be
/// shared.
fn describe(
    paths: &LibraryPaths,
    logs: &[String],
    check: Option<Result<LibraryCheck, inkling_db::DbError>>,
) -> String {
    let size = |path: PathBuf| {
        std::fs::metadata(path).map_or_else(
            |_| "missing".to_owned(),
            |meta| match meta.len() / (1024 * 1024) {
                0 => "less than 1 MB".to_owned(),
                megabytes => format!("{megabytes} MB"),
            },
        )
    };
    let list = |counts: &[(String, i64)]| {
        let counts: Vec<String> = counts
            .iter()
            .map(|(name, count)| format!("{name} {count}"))
            .collect();
        if counts.is_empty() {
            "none".to_owned()
        } else {
            counts.join(", ")
        }
    };
    let mut text = format!(
        "# This computer\n\n\
         Written by `inkling triage`. It holds counts, nothing the user saved. The folder names at \
         the end can hold the user's name, so keep those out of anything public.\n\n\
         - inkling: {}\n\
         - System: {} {}\n\
         - Source: https://github.com/getinkling/inkling\n\n\
         ## Library\n\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    let database = paths.database();
    let mut unmerged = database.clone().into_os_string();
    unmerged.push("-wal");
    match check {
        None => text.push_str(
            "- There is no library database. Either inkling has never started on this account, or \
             its library is somewhere else.\n",
        ),
        Some(check) => {
            let _ = writeln!(
                text,
                "- Database: {}, not yet merged into it: {}",
                size(database),
                size(unmerged.into())
            );
            match check {
                Err(error) => {
                    let _ = writeln!(text, "- The database could not be checked: {error}");
                }
                Ok(check) => {
                    let (had, known) = check.migrations;
                    let _ = writeln!(
                        text,
                        "- Schema changes applied: {had} (this version of inkling knows {known})\n\
                         - SQLite's quick check: {}\n\
                         - Items by kind: {}; in the Trash: {}\n\
                         - Background jobs by state: {}\n\
                         - Failed jobs by kind: {}",
                        check.integrity,
                        list(&check.items_by_kind),
                        check.trashed,
                        list(&check.jobs_by_status),
                        list(&check.failed_jobs),
                    );
                }
            }
        }
    }
    let copied = if logs.is_empty() {
        "none were found".to_owned()
    } else {
        logs.join(", ")
    };
    let _ = write!(
        text,
        "\n## Files\n\n\
         - Logs, copied beside this file into `logs/`: {copied}\n\
         - The live logs, to read again after the user repeats the problem: `{}`\n\
         - The library folder. **Never open anything in it but `logs`:** `{}`\n",
        paths.logs_dir().display(),
        paths.root().display(),
    );
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkling_db::LibraryDb;
    use inkling_protocol::rpc::CreateNoteInput;

    #[tokio::test]
    async fn the_folder_holds_the_guide_logs_and_counts_and_nothing_saved() {
        let library = tempfile::tempdir().expect("library");
        let elsewhere = tempfile::tempdir().expect("elsewhere");
        let paths = LibraryPaths::new(library.path());
        paths.ensure_dirs().expect("dirs");
        let db = LibraryDb::open(paths.database()).await.expect("database");
        db.create_note(CreateNoteInput {
            title: Some("Heron".to_owned()),
            body: "at the reservoir".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("note");
        std::fs::create_dir_all(paths.logs_dir()).expect("logs");
        std::fs::write(paths.logs_dir().join("inkling.log"), "started\n").expect("log");
        std::fs::write(paths.logs_dir().join("other.txt"), "not a log").expect("other");

        let folder = write_session(&paths, elsewhere.path())
            .await
            .expect("folder");

        let read = |name: &str| std::fs::read_to_string(folder.join(name)).expect("read");
        assert!(read("PLAYBOOK.md").contains("Never open the library"));
        assert_eq!(read("logs/inkling.log"), "started\n");
        assert!(!folder.join("logs/other.txt").exists());
        let context = read("context.md");
        assert!(context.contains("Items by kind: Note 1"), "{context}");
        assert!(!context.contains("Heron") && !context.contains("reservoir"));
    }

    #[tokio::test]
    async fn no_library_is_made_where_there_is_none() {
        let elsewhere = tempfile::tempdir().expect("elsewhere");
        let paths = LibraryPaths::new(elsewhere.path().join("nowhere"));

        let folder = write_session(&paths, elsewhere.path())
            .await
            .expect("folder");

        let context = std::fs::read_to_string(folder.join("context.md")).expect("context");
        assert!(context.contains("no library database"), "{context}");
        assert!(!paths.root().exists());
    }

    #[cfg(unix)]
    #[test]
    fn an_agent_is_one_that_can_be_run() {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = tempfile::tempdir().expect("tempdir");
        let path = folder.path().join("claude");
        std::fs::write(&path, "").expect("write");
        let search = folder.path().as_os_str();
        assert_eq!(find_command("claude", search), None);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("mode");
        assert_eq!(find_command("claude", search), Some(path));
        assert!(is_model_name("claude-opus-5[1m]"));
        assert!(!is_model_name("--dangerously") && !is_model_name("a b"));
    }
}
