//! Puts a new version of inkling in place for the Windows installer (build/installer.nsh).
//!
//! `apply` compares the app packed in the installer with the installed one and unpacks only the
//! files that differ, beside the running app. Then it closes the app and swaps those files in.
//! Until the last one is in, any failure leaves or brings back the old version.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod log;
mod package;
mod swap;
#[cfg(windows)]
mod windows;

use package::Package;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::exit;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const APP: &str = "inkling.exe";
/// Written by NSIS itself, so the packed app does not name them.
const FROM_NSIS: [&str; 2] = ["Uninstall inkling.exe", "uninstallerIcon.ico"];
/// How long the app may take to finish its captures and close the library.
const CLOSE_PATIENCE: Duration = Duration::from_secs(15);
/// How long another program may hold a file before the update gives up.
const SWAP_PATIENCE: Duration = Duration::from_secs(10);

/// apps/setup and build/installer.nsh read these. 1 to 5 are NSIS's and the uninstaller's own.
#[derive(Clone, Copy)]
enum Code {
    Done = 0,
    Unpack = 6,
    InUse = 7,
    /// Neither version is whole. The next login or the next run of setup puts the old one back.
    Stuck = 8,
    DiskFull = 9,
    Blocked = 10,
}

fn main() {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let option = |name: &str| {
        let at = args.iter().position(|arg| arg == name)?;
        args.get(at + 1).map(PathBuf::from)
    };
    let code = match (args.first().and_then(|arg| arg.to_str()), option("--to")) {
        (Some("apply"), Some(root)) => match option("--from") {
            Some(installer) => {
                let code = apply(&installer, &root);
                if let (Code::Done, Some(cache)) = (code, option("--cache")) {
                    keep_installer(&installer, &cache);
                }
                code
            }
            None => Code::Unpack,
        },
        (Some("recover"), Some(root)) => recover(&root),
        _ => Code::Unpack,
    };
    exit(code as i32);
}

fn unpack_failure(event: &str, error: &io::Error) -> Code {
    log::error(event, error);
    match error.raw_os_error() {
        // ERROR_HANDLE_DISK_FULL, ERROR_DISK_FULL
        Some(39 | 112) if cfg!(windows) => Code::DiskFull,
        // ERROR_VIRUS_INFECTED, ERROR_VIRUS_DELETED
        Some(225 | 226) if cfg!(windows) => Code::Blocked,
        _ => Code::Unpack,
    }
}

fn close_app(root: &Path) {
    #[cfg(windows)]
    {
        let started = Instant::now();
        let stopped = windows::close(root, APP, CLOSE_PATIENCE);
        log::info(&format!(
            "inkling closed  took={}ms  stopped={stopped}",
            started.elapsed().as_millis()
        ));
    }
    #[cfg(not(windows))]
    let _ = (root, APP, CLOSE_PATIENCE);
}

fn recover(root: &Path) -> Code {
    match swap::recover(root) {
        Ok(undone) => {
            if undone {
                log::info("an update that was cut short was undone");
            }
            #[cfg(windows)]
            windows::forget_recovery();
            Code::Done
        }
        Err(error) => {
            log::error("an update that was cut short could not be undone", &error);
            Code::Stuck
        }
    }
}

fn apply(installer: &Path, root: &Path) -> Code {
    let started = Instant::now();
    if swap::pending(root) {
        close_app(root);
        if let failed @ Code::Stuck = recover(root) {
            return failed;
        }
    }
    let progress = Progress::start();
    let (package, stale) = match swap::clean(root).and_then(|()| {
        let package = Package::open(installer)?;
        let stale = leftovers(root, &package)?;
        Ok((package, stale))
    }) {
        Ok(read) => read,
        Err(error) => return unpack_failure("the new version could not be read", &error),
    };
    let changed = package.changed(root);
    let bytes: u64 = changed.iter().map(|file| file.size).sum();
    progress.expect(bytes);
    let compared = started.elapsed();
    if let Err(error) = package.unpack(&changed, &swap::next(root), &|count| progress.add(count)) {
        let _ = swap::clean(root);
        return unpack_failure("the new version could not be unpacked", &error);
    }
    log::info(&format!(
        "the new version is unpacked  files={}  of={}  megabytes={}  compare={}ms  took={}ms",
        changed.len(),
        package.files.len(),
        bytes / 1_000_000,
        compared.as_millis(),
        started.elapsed().as_millis()
    ));

    close_app(root);
    let swapping = Instant::now();
    #[cfg(windows)]
    prepare_recovery(root);
    // The app itself goes last, so that whatever cuts a swap short most likely leaves it alone.
    let mut files: Vec<&Path> = changed.iter().map(|file| file.path.as_path()).collect();
    files.sort_by_key(|path| *path == Path::new(APP));
    let outcome = swap::swap(root, &files, &stale, SWAP_PATIENCE);
    #[cfg(windows)]
    if !matches!(outcome, Err(swap::Failure::Stuck(_))) {
        windows::forget_recovery();
    }
    match outcome {
        Ok(()) => {
            let _ = swap::clean(root);
            log::info(&format!(
                "the new version is in place  swap={}ms  took={}ms",
                swapping.elapsed().as_millis(),
                started.elapsed().as_millis()
            ));
            Code::Done
        }
        Err(swap::Failure::Undone { path, error }) => {
            log::error(
                "a file could not be replaced, so the old version stays",
                &error,
            );
            #[cfg(windows)]
            for name in windows::holders(&root.join(&path)) {
                log::info(&format!("it is in use  by={name}"));
            }
            #[cfg(not(windows))]
            let _ = path;
            let _ = swap::clean(root);
            match unpack_failure("the update was undone", &error) {
                Code::Unpack => Code::InUse,
                other => other,
            }
        }
        Err(swap::Failure::Stuck(error)) => {
            log::error("the old version could not be put back", &error);
            Code::Stuck
        }
    }
}

#[cfg(windows)]
fn prepare_recovery(root: &Path) {
    let program = swap::work(root).join("inkling-install.exe");
    let ready = env::current_exe()
        .and_then(|exe| fs::create_dir_all(swap::work(root)).map(|()| exe))
        .and_then(|exe| fs::copy(exe, &program))
        .and_then(|_| windows::recover_at_login(&program, root));
    // Only a power cut in the moment of the swap needs it, so an update goes on without.
    if let Err(error) = ready {
        log::error("recovery at login could not be set up", &error);
    }
}

/// Installed files that the new version does not have. In a folder without inkling, chosen for a
/// first install, every other file is the user's.
fn leftovers(root: &Path, package: &Package) -> io::Result<Vec<PathBuf>> {
    if !root.join(APP).exists() {
        return Ok(Vec::new());
    }
    let packed: std::collections::HashSet<String> = package
        .files
        .iter()
        .map(|file| file.path.to_string_lossy().to_lowercase())
        .collect();
    let mut stale = Vec::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(folder) = folders.pop() {
        let entries = match fs::read_dir(root.join(&folder)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        for entry in entries {
            let entry = entry?;
            let path = folder.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                if path != Path::new(swap::WORK) {
                    folders.push(path);
                }
            } else if !packed.contains(&path.to_string_lossy().to_lowercase())
                && !FROM_NSIS.iter().any(|name| path == Path::new(name))
            {
                stale.push(path);
            }
        }
    }
    Ok(stale)
}

/// Keeps the installer where electron-updater looks for it, so that the next update downloads
/// only what changed. A second name for the same bytes costs nothing; another drive needs a copy.
fn keep_installer(installer: &Path, cache: &Path) {
    let temporary = cache.with_extension("new");
    let _ = fs::remove_file(&temporary);
    let kept = cache
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| {
            fs::hard_link(installer, &temporary)
                .or_else(|_| fs::copy(installer, &temporary).map(drop))
        })
        .and_then(|()| fs::rename(&temporary, cache));
    if let Err(error) = kept {
        let _ = fs::remove_file(&temporary);
        log::error("the next update will download in full", &error);
    }
}

/// Tells the setup window how far unpacking is, through the file it names.
struct Progress {
    file: Option<PathBuf>,
    total: AtomicU64,
    done: AtomicU64,
    told: AtomicU64,
}

impl Progress {
    fn start() -> Self {
        Self {
            file: env::var_os("INKLING_SETUP_PROGRESS").map(PathBuf::from),
            total: AtomicU64::new(0),
            done: AtomicU64::new(0),
            told: AtomicU64::new(0),
        }
    }

    fn expect(&self, bytes: u64) {
        self.total.store(bytes, Ordering::Relaxed);
    }

    fn add(&self, bytes: u64) {
        let Some(file) = &self.file else { return };
        let done = self.done.fetch_add(bytes, Ordering::Relaxed) + bytes;
        let percent = done * 100 / self.total.load(Ordering::Relaxed).max(1);
        if self.told.fetch_max(percent, Ordering::Relaxed) < percent {
            let _ = fs::write(file, percent.to_string());
        }
    }
}

#[cfg(test)]
pub fn scratch(name: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!("inkling-install-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_replaces_adds_and_removes_and_keeps_what_nsis_wrote() {
        let dir = scratch("apply");
        let (setup, root) = (dir.join("setup.exe"), dir.join("inkling"));
        package::tests::installer(&setup, &[(APP, b"new"), ("resources/added", b"added")]);
        fs::create_dir_all(root.join("resources")).unwrap();
        fs::write(root.join(APP), "old").unwrap();
        fs::write(root.join("resources/gone"), "gone").unwrap();
        fs::write(root.join(FROM_NSIS[0]), "uninstaller").unwrap();
        assert!(matches!(apply(&setup, &root), Code::Done));
        assert_eq!(fs::read(root.join(APP)).unwrap(), b"new");
        assert_eq!(fs::read(root.join("resources/added")).unwrap(), b"added");
        assert!(!root.join("resources/gone").exists());
        assert!(root.join(FROM_NSIS[0]).exists());
        assert!(!swap::work(&root).exists());
    }

    #[test]
    fn a_first_install_starts_from_nothing() {
        let dir = scratch("apply-first");
        let (setup, root) = (dir.join("setup.exe"), dir.join("inkling"));
        package::tests::installer(&setup, &[(APP, b"new")]);
        assert!(matches!(apply(&setup, &root), Code::Done));
        assert_eq!(fs::read(root.join(APP)).unwrap(), b"new");
    }

    #[test]
    fn a_first_install_leaves_the_files_of_the_user() {
        let dir = scratch("apply-shared");
        let (setup, root) = (dir.join("setup.exe"), dir.join("Tools"));
        package::tests::installer(&setup, &[(APP, b"new")]);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("notes.txt"), "mine").unwrap();
        assert!(matches!(apply(&setup, &root), Code::Done));
        assert_eq!(fs::read(root.join("notes.txt")).unwrap(), b"mine");
    }

    #[test]
    fn a_damaged_installer_leaves_the_old_version() {
        let dir = scratch("apply-damaged");
        let (setup, root) = (dir.join("setup.exe"), dir.join("inkling"));
        fs::write(&setup, "MZ").unwrap();
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(APP), "old").unwrap();
        assert!(matches!(apply(&setup, &root), Code::Unpack));
        assert_eq!(fs::read(root.join(APP)).unwrap(), b"old");
    }

    #[test]
    fn the_kept_installer_outlives_the_download() {
        let dir = scratch("keep");
        let (setup, cache) = (dir.join("setup.exe"), dir.join("updater/installer.exe"));
        fs::write(&setup, "new").unwrap();
        fs::create_dir_all(cache.parent().unwrap()).unwrap();
        fs::write(&cache, "old").unwrap();
        keep_installer(&setup, &cache);
        fs::remove_file(&setup).unwrap();
        assert_eq!(fs::read(&cache).unwrap(), b"new");
    }
}
