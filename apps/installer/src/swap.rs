//! Puts unpacked files into the install folder so that the old version stays whole until the new
//! one is. Every file moves in with one atomic rename over the old one, whose backup is taken
//! first, so each path always holds either its old or its new bytes. A journal written before
//! the first move lets a later run, or the next login, undo a swap that was cut short.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Inside the install folder, so it is on the same volume and as writable as the app itself.
pub const WORK: &str = ".update";
const NEXT: &str = "next";
const PREVIOUS: &str = "previous";
const JOURNAL: &str = "journal";
<<<<<<< HEAD
const LOCK: &str = "lock";
/// This program's own copy, which outlives the version it replaces.
pub const PROGRAM: &str = "inkling-install.exe";
=======
>>>>>>> origin/main

pub fn work(root: &Path) -> PathBuf {
    root.join(WORK)
}

pub fn next(root: &Path) -> PathBuf {
    work(root).join(NEXT)
}

<<<<<<< HEAD
/// Held by the one run that may change the work folder; gone with the process that holds it.
pub fn lock(root: &Path, patience: Duration) -> io::Result<File> {
    fs::create_dir_all(work(root))?;
    let file = File::create(work(root).join(LOCK))?;
    retry(Instant::now() + patience, || {
        file.try_lock().map_err(|error| match error {
            fs::TryLockError::Error(error) => error,
            fs::TryLockError::WouldBlock => io::ErrorKind::WouldBlock.into(),
        })
    })?;
    Ok(file)
}

=======
>>>>>>> origin/main
/// An earlier swap was cut short and still has to be undone.
pub fn pending(root: &Path) -> bool {
    work(root).join(JOURNAL).exists()
}

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Replace,
    Add,
    Remove,
}

pub enum Failure {
    /// The old version is back.
    Undone { path: PathBuf, error: io::Error },
    /// Some old files could not be put back; the journal stays for `recover`.
    Stuck(io::Error),
}

fn retry<T>(until: Instant, mut act: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut pause = Duration::from_millis(20);
    loop {
        match act() {
            Ok(value) => return Ok(value),
            Err(error) if error.kind() == io::ErrorKind::NotFound || Instant::now() >= until => {
                return Err(error)
            }
            // Antivirus and search indexers hold a file for a moment.
            Err(_) => sleep(pause),
        }
        pause = (pause * 2).min(Duration::from_millis(250));
    }
}

fn parent(path: &Path) -> io::Result<()> {
    path.parent().map_or(Ok(()), fs::create_dir_all)
}

/// Swaps the unpacked `files` in and takes `extra`, files the new version no longer has, out.
pub fn swap(
    root: &Path,
    files: &[&Path],
    extra: &[PathBuf],
    patience: Duration,
) -> Result<(), Failure> {
    let undone = |path: &Path, error| Failure::Undone {
        path: path.to_path_buf(),
        error,
    };
    let previous = work(root).join(PREVIOUS);
    let mut steps: Vec<(Step, &Path)> = files
        .iter()
        .map(|path| match root.join(path).symlink_metadata() {
            Ok(_) => (Step::Replace, *path),
            Err(_) => (Step::Add, *path),
        })
        .collect();
    // The journal is text, so a leftover file whose name is not is left where it is.
    let extra = extra.iter().filter(|path| path.to_str().is_some());
    steps.extend(extra.map(|path| (Step::Remove, path.as_path())));

    for (step, path) in &steps {
        if *step == Step::Replace {
            let (live, backup) = (root.join(path), previous.join(path));
            parent(&backup)
                .and_then(|()| {
<<<<<<< HEAD
                    // A finished swap may have left its backups behind.
                    let _ = fs::remove_file(&backup);
=======
>>>>>>> origin/main
                    fs::hard_link(&live, &backup).or_else(|_| fs::copy(&live, &backup).map(drop))
                })
                .map_err(|error| undone(path, error))?;
        }
    }
    write_journal(root, &steps).map_err(|error| undone(Path::new(JOURNAL), error))?;

    let until = Instant::now() + patience;
    let staged = next(root);
    for (step, path) in &steps {
        let live = root.join(path);
        let moved = match step {
            Step::Replace | Step::Add => {
                parent(&live).and_then(|()| retry(until, || fs::rename(staged.join(path), &live)))
            }
            Step::Remove => {
                let backup = previous.join(path);
                // A leftover does no harm, so one that is in use is not worth failing for.
                let _ = parent(&backup).and_then(|()| fs::rename(&live, &backup));
                Ok(())
            }
        };
        if let Err(error) = moved {
            return Err(match recover(root) {
                Ok(_) => undone(path, error),
                Err(error) => Failure::Stuck(error),
            });
        }
    }
    // Without its journal the swap can no longer be undone, so this is where the update counts.
    if let Err(error) = retry(until, || fs::remove_file(work(root).join(JOURNAL))) {
        return Err(match recover(root) {
            Ok(_) => undone(Path::new(JOURNAL), error),
            Err(error) => Failure::Stuck(error),
        });
    }
    for path in extra_folders(&steps) {
        // Only an empty folder goes.
        let _ = fs::remove_dir(root.join(path));
    }
    Ok(())
}

fn extra_folders(steps: &[(Step, &Path)]) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = steps
        .iter()
        .filter(|(step, _)| *step == Step::Remove)
        .flat_map(|(_, path)| path.ancestors().skip(1).map(Path::to_path_buf))
        .filter(|path| !path.as_os_str().is_empty())
        .collect();
    folders.sort_by_key(|path| std::cmp::Reverse(path.components().count()));
    folders.dedup();
    folders
}

fn write_journal(root: &Path, steps: &[(Step, &Path)]) -> io::Result<()> {
    let mut text = String::new();
    for (step, path) in steps {
        let path = path.to_str().ok_or(io::ErrorKind::InvalidInput)?;
        let step = match step {
            Step::Replace => "replace",
            Step::Add => "add",
            Step::Remove => "remove",
        };
        text.push_str(&format!("{step}\t{path}\n"));
    }
    // The end line tells a whole journal from one whose writing was cut short.
    text.push_str("end\n");
    let mut file = File::create(work(root).join(JOURNAL))?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

/// Puts the old version back if a swap was cut short. False when there was nothing to undo.
pub fn recover(root: &Path) -> io::Result<bool> {
    let journal = work(root).join(JOURNAL);
    let text = match fs::read_to_string(&journal) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    // Nothing moves before the journal is whole.
    if text.ends_with("end\n") {
        let until = Instant::now() + Duration::from_secs(5);
        let previous = work(root).join(PREVIOUS);
        for line in text.lines() {
            let Some((step, path)) = line.split_once('\t') else {
                continue;
            };
            let (live, backup) = (root.join(path), previous.join(path));
            let undone = match step {
                "add" => retry(until, || fs::remove_file(&live)),
                _ => parent(&live).and_then(|()| retry(until, || fs::rename(&backup, &live))),
            };
            // Not there: this step never ran, or an earlier recovery already undid it.
            match undone {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
    }
    retry(Instant::now() + Duration::from_secs(5), || {
        fs::remove_file(&journal)
    })?;
    Ok(true)
}

<<<<<<< HEAD
/// Clears the work folder. Best effort: what stays is replaced or removed by the next run.
pub fn clean(root: &Path) {
    let _ = fs::remove_dir_all(work(root));
=======
/// Clears what an earlier run left. Call it only after `recover`.
pub fn clean(root: &Path) -> io::Result<()> {
    match fs::remove_dir_all(work(root)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
>>>>>>> origin/main
}

#[cfg(test)]
mod tests {
    use super::*;

    fn install(name: &str) -> PathBuf {
        let root = crate::scratch(name).join("inkling");
        fs::create_dir_all(root.join("resources/old")).unwrap();
        fs::write(root.join("app.exe"), "old app").unwrap();
        fs::write(root.join("resources/a"), "old a").unwrap();
        fs::write(root.join("resources/old/gone"), "gone").unwrap();
        fs::create_dir_all(next(&root).join("resources/new")).unwrap();
        fs::write(next(&root).join("app.exe"), "new app").unwrap();
        fs::write(next(&root).join("resources/a"), "new a").unwrap();
        fs::write(next(&root).join("resources/new/b"), "b").unwrap();
        root
    }

    fn read(root: &Path, path: &str) -> Option<String> {
        fs::read_to_string(root.join(path)).ok()
    }

    fn assert_old(root: &Path) {
        assert_eq!(read(root, "app.exe").as_deref(), Some("old app"));
        assert_eq!(read(root, "resources/a").as_deref(), Some("old a"));
        assert_eq!(read(root, "resources/old/gone").as_deref(), Some("gone"));
        assert_eq!(read(root, "resources/new/b"), None);
    }

    const GONE: &str = "resources/old/gone";

    #[test]
    fn a_swap_leaves_only_the_new_version() {
        let root = install("swap-whole");
        let files = ["app.exe", "resources/a", "resources/new/b"].map(Path::new);
        assert!(swap(&root, &files, &[GONE.into()], Duration::ZERO).is_ok());
        assert_eq!(read(&root, "app.exe").as_deref(), Some("new app"));
        assert_eq!(read(&root, "resources/a").as_deref(), Some("new a"));
        assert_eq!(read(&root, "resources/new/b").as_deref(), Some("b"));
        assert!(!root.join("resources/old").exists());
        assert!(!recover(&root).unwrap());
        assert_eq!(read(&root, "app.exe").as_deref(), Some("new app"));
<<<<<<< HEAD
        clean(&root);
=======
        clean(&root).unwrap();
>>>>>>> origin/main
        assert!(!work(&root).exists());
    }

    #[test]
    fn a_file_that_cannot_move_in_brings_the_old_version_back() {
        let root = install("swap-missing");
        // As when antivirus takes an unpacked file away.
        fs::remove_file(next(&root).join("resources/new/b")).unwrap();
        let files = ["app.exe", "resources/a", "resources/new/b"].map(Path::new);
        let failure = swap(&root, &files, &[GONE.into()], Duration::ZERO);
        assert!(matches!(failure, Err(Failure::Undone { path, .. }) if path == files[2]));
        assert_old(&root);
        assert!(!recover(&root).unwrap());
    }

    #[test]
    fn a_swap_cut_short_anywhere_is_undone() {
        let files = ["app.exe", "resources/a", "resources/new/b"].map(Path::new);
        for moved in 0..=files.len() {
            let root = install(&format!("swap-cut-{moved}"));
            let previous = work(&root).join(PREVIOUS);
            fs::create_dir_all(previous.join("resources")).unwrap();
            for path in &files[..2] {
                fs::hard_link(root.join(path), previous.join(path)).unwrap();
            }
            let steps = [
                (Step::Replace, files[0]),
                (Step::Replace, files[1]),
                (Step::Add, files[2]),
                (Step::Remove, Path::new(GONE)),
            ];
            write_journal(&root, &steps).unwrap();
            for path in &files[..moved] {
                parent(&root.join(path)).unwrap();
                fs::rename(next(&root).join(path), root.join(path)).unwrap();
            }
            assert!(recover(&root).unwrap());
            assert_old(&root);
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_file_in_use_brings_the_old_version_back() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = install("swap-in-use");
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(root.join("resources/a"))
            .unwrap();
        let files = ["app.exe", "resources/a", "resources/new/b"].map(Path::new);
        let failure = swap(&root, &files, &[], Duration::from_millis(200));
        assert!(matches!(failure, Err(Failure::Undone { path, .. }) if path == files[1]));
        drop(held);
        assert_old(&root);
    }
}
