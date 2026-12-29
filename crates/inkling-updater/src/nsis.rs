//! Updating a copy that the Windows installer put in place.
//!
//! Windows will not overwrite a running program but will rename one, so inkling's are
//! moved aside and the installer runs silently while the app is still up. A failure
//! puts them back, and the app says why.
//!
//! What this needs from the installer (`inkling-xtask`, `package windows`):
//! `/S` installs for the current user without asking anything, `/D=` is honoured, it
//! leaves `Uninstall.exe` beside the programs, and it starts and stops nothing.
//! A new file that inkling holds open while running belongs in [`PROGRAMS`].

use crate::model::UpdateError;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What the installer puts in its folder that may be running. The app comes first.
const PROGRAMS: [&str; 3] = [
    "inkling-app.exe",
    "inkling-library.exe",
    "inkling-command.exe",
];
/// Ends the name of a program moved aside. A later launch deletes it.
const MOVED_ASIDE: &str = ".inkling-old";

/// Whether the installer put the app `exe` where it is. The portable zip has no
/// uninstaller, so it is never installed over.
pub(crate) fn installed(exe: &Path) -> bool {
    exe.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(PROGRAMS[0]))
        && exe
            .parent()
            .is_some_and(|dir| dir.join("Uninstall.exe").is_file())
}

/// Replaces the copy `exe` belongs to. `run_setup` installs into the folder it is
/// given and answers whether the installer succeeded.
pub(crate) fn install(
    exe: &Path,
    run_setup: impl FnOnce(&Path) -> std::io::Result<bool>,
) -> Result<(), UpdateError> {
    let failed = |why: String| {
        UpdateError::Install(format!(
            "{why} inkling was left as it was. Try again, or install the new version by hand."
        ))
    };
    let dir = exe
        .parent()
        .ok_or_else(|| failed("inkling's folder could not be found.".to_owned()))?;
    let moved =
        move_aside(dir).map_err(|err| failed(format!("inkling's files are in use: {err}.")))?;
    let why = match run_setup(dir) {
        Ok(true) if exe.is_file() => return Ok(()),
        Ok(_) => "The installer didn't finish.".to_owned(),
        Err(err) => format!("The installer couldn't start: {err}."),
    };
    put_back(&moved);
    Err(failed(why))
}

/// Runs the installer over `dir` with no window of its own, and waits for it.
pub(crate) fn run_silently(setup: &Path, dir: &Path) -> std::io::Result<bool> {
    let mut command = Command::new(setup);
    command
        .arg("/S")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // NSIS takes everything after `/D=` as the folder, so it goes last and unquoted.
    let mut folder = OsString::from("/D=");
    folder.push(dir);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::raw_arg(&mut command, folder);
    #[cfg(not(windows))]
    command.arg(folder);
    command.status().map(|status| status.success())
}

/// Deletes what an earlier update moved aside. A program still running is left for
/// the next launch.
pub(crate) fn remove_leftovers(exe: &Path) {
    let Some(entries) = exe.parent().and_then(|dir| fs::read_dir(dir).ok()) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.ends_with(MOVED_ASIDE) && PROGRAMS.iter().any(|program| name.starts_with(program)) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Each program's own path and where it was moved to.
type Moved = Vec<(PathBuf, PathBuf)>;

fn move_aside(dir: &Path) -> std::io::Result<Moved> {
    let mut moved = Moved::new();
    for name in PROGRAMS {
        let original = dir.join(name);
        if !original.is_file() {
            continue;
        }
        let aside = dir.join(format!("{name}.{}{MOVED_ASIDE}", std::process::id()));
        if let Err(err) = fs::rename(&original, &aside) {
            put_back(&moved);
            return Err(err);
        }
        moved.push((original, aside));
    }
    Ok(moved)
}

fn put_back(moved: &Moved) {
    for (original, aside) in moved {
        // Whatever the installer got part way through writing.
        let _ = fs::remove_file(original);
        if let Err(err) = fs::rename(aside, original) {
            tracing::error!(error = %err, program = %original.display(), "could not be put back");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::{TempDir, tempdir};

    fn installation() -> (TempDir, PathBuf) {
        let dir = tempdir().expect("tempdir");
        for name in ["inkling-app.exe", "inkling-command.exe", "Uninstall.exe"] {
            fs::write(dir.path().join(name), b"old").expect("write");
        }
        fs::write(dir.path().join("neighbour.exe"), b"theirs").expect("write");
        let exe = dir.path().join("inkling-app.exe");
        (dir, exe)
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .expect("dir")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn only_an_installed_app_is_updated() {
        let (dir, exe) = installation();
        assert!(installed(&exe));
        assert!(!installed(&dir.path().join("inkling-command.exe")));
        fs::remove_file(dir.path().join("Uninstall.exe")).expect("remove");
        assert!(!installed(&exe));
    }

    #[test]
    fn the_installer_writes_over_names_that_are_free_and_leftovers_go_later() {
        let (dir, exe) = installation();
        install(&exe, |folder| {
            assert_eq!(folder, dir.path());
            assert!(!exe.exists(), "the running app was not moved aside");
            fs::write(&exe, b"new").map(|()| true)
        })
        .expect("install");
        assert_eq!(fs::read(&exe).expect("read"), b"new");
        assert_eq!(names(dir.path()).len(), 5);

        remove_leftovers(&exe);
        assert_eq!(
            names(dir.path()),
            ["Uninstall.exe", "inkling-app.exe", "neighbour.exe"]
        );
    }

    #[test]
    fn a_failed_install_leaves_the_old_copy() {
        type Setup = fn(&Path) -> std::io::Result<bool>;
        let before = names(installation().0.path());
        let outcomes: [Setup; 3] = [
            // Stopped part way through writing.
            |dir| fs::write(dir.join("inkling-app.exe"), b"half").map(|()| false),
            // Said it worked and wrote no app.
            |_| Ok(true),
            |_| Err(std::io::Error::other("blocked")),
        ];
        for setup in outcomes {
            let (dir, exe) = installation();
            let err = install(&exe, setup).expect_err("fails");
            assert!(err.to_string().contains("left as it was"), "{err}");
            assert_eq!(fs::read(&exe).expect("read"), b"old");
            assert_eq!(names(dir.path()), before);
        }
    }
}
