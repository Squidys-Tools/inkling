//! Auto-import: folders whose new screenshots are saved as they appear, while the user has that
//! turned on. `apps/desktop/src/capture/screenshot-import.ts`, whose settings file this shares.

use crate::database::Library;
use crate::files::save_picture;
use crate::inbox::open_file;
use crate::log::{self, Described};
use crate::socket::resolve;
use crate::text::read_json;
use notify::{RecursiveMode, Watcher};
use serde_json::{json, Map, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};
use tokio::sync::{Mutex, Notify};

const MAX_BYTES: u64 = 50 * 1024 * 1024;
const MAX_FILES: usize = 4096;
const MAX_FOLDERS: usize = 16;
const EXTENSIONS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];
/// Finds what the system's own notice of a change missed.
const POLL: Duration = Duration::from_secs(2);
/// How long a new file has to stay as it is before it is read.
const STABLE: Duration = Duration::from_millis(100);

/// What each file in a folder looked like when it was last dealt with.
type Seen = Map<String, Value>;

#[derive(Clone)]
struct Folder {
    directory: PathBuf,
    seen: Seen,
}

#[derive(Clone)]
struct Preferences {
    enabled: bool,
    folders: Vec<Folder>,
}

/// What one watched folder is doing now; never saved.
#[derive(Default)]
struct Watch {
    watcher: Option<notify::RecommendedWatcher>,
    /// Where the folder really was when it was accepted.
    root: Option<PathBuf>,
    problem: Option<Problem>,
}

#[derive(Clone)]
struct Problem {
    status: &'static str,
    message: String,
}

struct State {
    preferences: Preferences,
    watches: HashMap<PathBuf, Watch>,
    /// A problem that belongs to no one folder: unreadable settings or a failed change.
    problem: Option<String>,
    imported: u64,
}

pub struct Screenshots {
    preferences_path: PathBuf,
    state: RefCell<State>,
    /// Counts the changes to the settings, so a scan begun before one stops.
    generation: Cell<u64>,
    is_changing: Cell<bool>,
    is_closed: Cell<bool>,
    /// Held through a scan or a change to the settings.
    busy: Mutex<()>,
    changed: Arc<Notify>,
}

/// Why a folder could not be read.
enum Failure {
    Io(io::Error),
    Said(String),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Failure::Io(error)
    }
}

impl Described for Failure {
    fn described(&self) -> Value {
        match self {
            Failure::Io(error) => error.described(),
            Failure::Said(message) => message.described(),
        }
    }
}

impl Failure {
    fn problem(&self) -> Problem {
        match self {
            Failure::Io(error) if error.kind() == io::ErrorKind::NotFound => Problem {
                status: "missing-folder",
                message: "Folder not found. Put it back or remove it here.".into(),
            },
            Failure::Said(message) if message.starts_with("This folder") => Problem {
                status: "error",
                message: message.clone(),
            },
            _ => Problem {
                status: "error",
                message: "Couldn’t read or save a file from this folder. Check it and try again."
                    .into(),
            },
        }
    }

    fn message(self) -> String {
        match self {
            Failure::Io(error) => error.to_string(),
            Failure::Said(message) => message,
        }
    }
}

/// `ino:size:mtimeMs`, each number as JavaScript prints it: the settings file outlives the switch
/// from one service to the other, and a file that looked changed would be imported.
#[cfg_attr(not(windows), allow(unused_variables))]
fn signature(found: &Metadata, path: &Path) -> io::Result<String> {
    #[cfg(unix)]
    let ino = std::os::unix::fs::MetadataExt::ino(found);
    #[cfg(windows)]
    let ino = winapi_util::file::information(&open_file(path)?)?.file_index();
    let since = found.modified()?.duration_since(UNIX_EPOCH);
    let (seconds, nanos) = match since {
        Ok(since) => (since.as_secs() as f64, since.subsec_nanos()),
        // Before 1970, counted down from the second below.
        Err(before) => {
            let before = before.duration();
            match before.subsec_nanos() {
                0 => (-(before.as_secs() as f64), 0),
                nanos => (-(before.as_secs() as f64) - 1.0, 1_000_000_000 - nanos),
            }
        }
    };
    let modified = seconds * 1_000.0 + f64::from(nanos) / 1_000_000.0;
    Ok(format!(
        "{}:{}:{}",
        ino as f64,
        found.len(),
        as_script(modified)
    ))
}

/// Rust rounds a number halfway between two shortest ones up, and JavaScript to the even one.
fn as_script(number: f64) -> String {
    ryu_js::Buffer::new().format(number).to_string()
}

struct Row {
    name: String,
    stamp: String,
    size: u64,
}

fn pictures(directory: &Path) -> Result<Vec<Row>, Failure> {
    let mut rows = Vec::new();
    for (count, entry) in fs::read_dir(directory)?.enumerate() {
        if count == MAX_FILES {
            return Err(Failure::Said(
                "This folder has too many files. Choose a smaller screenshots folder.".into(),
            ));
        }
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let is_picture = Path::new(&name)
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| EXTENSIONS.contains(&extension.to_lowercase().as_str()));
        if name.starts_with('.') || !is_picture || !entry.file_type()?.is_file() {
            continue;
        }
        let path = entry.path();
        let found = fs::symlink_metadata(&path)
            .and_then(|found| Ok((signature(&found, &path)?, found.is_file(), found.len())));
        match found {
            Ok((stamp, true, size)) => rows.push(Row { name, stamp, size }),
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
    }
    Ok(rows)
}

/// Files already in a folder when it starts being watched are never imported.
fn checkpoint(directory: &Path) -> Result<(PathBuf, Seen), Failure> {
    let root = fs::canonicalize(directory)?;
    let seen = pictures(directory)?
        .into_iter()
        .map(|row| (row.name, json!(row.stamp)))
        .collect();
    Ok((root, seen))
}

/// Disk work, which waits for a drive, off the thread that answers calls.
async fn on_disk<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| Err(Failure::Said(error.to_string())))
}

/// Reads the current file and the single-folder one that earlier versions wrote.
fn parse(saved: &Value) -> Option<Preferences> {
    let enabled = saved["enabled"].as_bool()?;
    let folder = |given: &Value| {
        let seen = given["seen"].as_object()?;
        let is_seen = seen.len() <= MAX_FILES && seen.values().all(Value::is_string);
        let directory = resolve(Path::new(given["directory"].as_str()?)).ok()?;
        is_seen.then(|| Folder {
            directory,
            seen: seen.clone(),
        })
    };
    let Some(given) = saved.get("folders") else {
        let folders = vec![folder(saved)?];
        return Some(Preferences { enabled, folders });
    };
    let given = given
        .as_array()
        .filter(|given| (1..=MAX_FOLDERS).contains(&given.len()))?;
    let mut folders: Vec<Folder> = Vec::new();
    for one in given {
        let one = folder(one)?;
        if !folders.iter().any(|other| other.directory == one.directory) {
            folders.push(one);
        }
    }
    Some(Preferences { enabled, folders })
}

fn persist(path: &Path, preferences: &Preferences) -> io::Result<()> {
    let folders: Vec<_> = preferences
        .folders
        .iter()
        .map(|folder| json!({ "directory": folder.directory, "seen": folder.seen }))
        .collect();
    let text = json!({ "enabled": preferences.enabled, "folders": folders }).to_string() + "\n";
    if !preferences.enabled {
        // Off must not depend on making a file beside this one: the folder may have become
        // unwritable since On. This empties the record first, so a write that is cut short leaves
        // one that reads as damaged, and import stays off.
        let mut options = OpenOptions::new();
        options.write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::custom_flags(
            &mut options,
            libc::O_NOFOLLOW | libc::O_NONBLOCK,
        );
        match options.open(path) {
            Ok(mut file) => {
                if !file.metadata()?.is_file() {
                    return Err(io::Error::other(
                        "Screenshot preferences must be a regular file.",
                    ));
                }
                file.set_len(0)?;
                file.sync_all()?;
                file.write_all(text.as_bytes())?;
                return file.sync_all();
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            // With the old On record gone, the next start is off as well.
            Err(error) => fs::remove_file(path).map_err(|_| error)?,
        }
    }
    let temporary = path.with_extension(format!("json.{}.tmp", std::process::id()));
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let saved = options
        .open(&temporary)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .and_then(|()| fs::rename(&temporary, path));
    if saved.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    saved
}

impl Screenshots {
    pub fn new(library_directory: &Path, pictures_directory: &Path) -> Self {
        Screenshots {
            preferences_path: library_directory.join("screenshot-import.json"),
            state: RefCell::new(State {
                preferences: Preferences {
                    enabled: false,
                    folders: vec![Folder {
                        directory: pictures_directory.join("Screenshots"),
                        seen: Seen::new(),
                    }],
                },
                watches: HashMap::new(),
                problem: None,
                imported: 0,
            }),
            generation: Cell::default(),
            is_changing: Cell::default(),
            is_closed: Cell::default(),
            busy: Mutex::new(()),
            changed: Arc::new(Notify::new()),
        }
    }

    fn load(&self) {
        let read = match fs::read(&self.preferences_path) {
            Ok(text) => parse(&read_json(&text).unwrap_or_default())
                .ok_or_else(|| Failure::Said("the settings are not valid".into())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return,
            Err(error) => Err(error.into()),
        };
        let mut state = self.state.borrow_mut();
        match read {
            Ok(preferences) => {
                let folders = preferences.folders.iter();
                state.watches = folders
                    .map(|folder| (folder.directory.clone(), Watch::default()))
                    .collect();
                state.preferences = preferences;
            }
            Err(error) => {
                log::failed("the auto-import settings could not be read", &error);
                state.problem =
                    Some("Screenshot preferences could not be read. Import remains off.".into());
            }
        }
    }

    pub async fn state(&self) -> Value {
        // Not `busy`: a scan can take a while, and what it found so far is worth showing.
        self.snapshot()
    }

    fn snapshot(&self) -> Value {
        let state = self.state.borrow();
        let enabled = state.preferences.enabled;
        let mut worst = "off";
        let folders: Vec<_> = state
            .preferences
            .folders
            .iter()
            .map(|folder| {
                let problem = state
                    .watches
                    .get(&folder.directory)
                    .filter(|_| enabled)
                    .map(|watch| watch.problem.as_ref());
                let status = match problem {
                    Some(Some(problem)) => problem.status,
                    Some(None) => "watching",
                    None => "off",
                };
                let badness = |status| {
                    ["off", "watching", "missing-folder", "error"]
                        .iter()
                        .position(|known| *known == status)
                };
                if badness(status) > badness(worst) {
                    worst = status;
                }
                let message = problem.flatten().map(|problem| &problem.message);
                json!({ "directory": folder.directory, "status": status, "message": message })
            })
            .collect();
        json!({
            "enabled": enabled,
            "folders": folders,
            "status": if state.problem.is_some() { "error" } else { worst },
            "imported": state.imported,
            "message": state.problem,
        })
    }

    fn is_live(&self, generation: u64) -> bool {
        !self.is_closed.get()
            && generation == self.generation.get()
            && self.state.borrow().preferences.enabled
    }

    /// Stops the scan in progress and the folders' own notices.
    fn halt(&self) {
        self.generation.set(self.generation.get() + 1);
        for watch in self.state.borrow_mut().watches.values_mut() {
            watch.watcher = None;
        }
    }

    pub async fn close(&self) {
        self.is_closed.set(true);
        self.halt();
        let _done = self.busy.lock().await;
    }

    fn fail(&self, directory: &Path, failure: &Failure) {
        if let Some(watch) = self.state.borrow_mut().watches.get_mut(directory) {
            // The folder is read again every few seconds, so only the first in a row is logged.
            if watch.problem.is_none() {
                log::failed("auto-import has a problem", failure);
            }
            watch.problem = Some(failure.problem());
        }
    }

    /// Asks the system to say when a folder changes.
    fn watch(&self) {
        let mut state = self.state.borrow_mut();
        if !state.preferences.enabled || self.is_closed.get() {
            return;
        }
        for (directory, watch) in &mut state.watches {
            let changed = self.changed.clone();
            // Without it, the folder is still read every two seconds.
            watch.watcher = notify::recommended_watcher(move |_| changed.notify_one())
                .and_then(|mut watcher| {
                    watcher.watch(directory, RecursiveMode::NonRecursive)?;
                    Ok(watcher)
                })
                .ok();
        }
    }
}

/// Reads the settings and then watches, for as long as the service runs.
pub async fn run(library: Rc<Library>) {
    let screenshots = &library.screenshots;
    screenshots.watch();
    loop {
        if screenshots.state.borrow().preferences.enabled {
            scan(&library).await;
            let _ = tokio::time::timeout(POLL, screenshots.changed.notified()).await;
        } else {
            screenshots.changed.notified().await;
        }
        if screenshots.is_closed.get() {
            return;
        }
    }
}

/// Before anything asks about them, so nobody sees import as off while it is on.
pub fn load(library: &Library) {
    library.screenshots.load();
}

async fn scan(library: &Rc<Library>) {
    let screenshots = &library.screenshots;
    let _busy = screenshots.busy.lock().await;
    let generation = screenshots.generation.get();
    let directories: Vec<_> = {
        let state = screenshots.state.borrow();
        let folders = state.preferences.folders.iter();
        folders.map(|folder| folder.directory.clone()).collect()
    };
    // One folder that cannot be read never stops the others.
    for directory in directories {
        if !screenshots.is_live(generation) {
            return;
        }
        match scan_folder(library, &directory, generation).await {
            Err(failure) if screenshots.is_live(generation) => {
                screenshots.fail(&directory, &failure);
            }
            _ => {}
        }
    }
}

async fn scan_folder(
    library: &Rc<Library>,
    directory: &Path,
    generation: u64,
) -> Result<(), Failure> {
    let screenshots = &library.screenshots;
    let accepted = screenshots
        .state
        .borrow()
        .watches
        .get(directory)
        .and_then(|watch| watch.root.clone());
    let folder = directory.to_path_buf();
    let (root, rows) = on_disk(move || {
        let root = fs::canonicalize(&folder)?;
        if accepted.is_some_and(|accepted| accepted != root) {
            return Err(Failure::Said(
                "Screenshots folder changed its target.".into(),
            ));
        }
        Ok((root, pictures(&folder)?))
    })
    .await?;
    if !screenshots.is_live(generation) {
        return Ok(());
    }
    let new: Vec<Row> = {
        let mut state = screenshots.state.borrow_mut();
        if let Some(watch) = state.watches.get_mut(directory) {
            watch.root = Some(root.clone());
        }
        let folders = &mut state.preferences.folders;
        let Some(folder) = folders
            .iter_mut()
            .find(|folder| folder.directory == directory)
        else {
            return Ok(());
        };
        let names: std::collections::HashSet<_> = rows.iter().map(|row| &row.name).collect();
        folder.seen.retain(|name, _| names.contains(name));
        rows.into_iter()
            .filter(|row| (1..=MAX_BYTES).contains(&row.size))
            .filter(|row| folder.seen.get(&row.name) != Some(&json!(row.stamp)))
            .collect()
    };
    let mut is_refused = false;
    for row in new {
        tokio::time::sleep(STABLE).await;
        if !screenshots.is_live(generation) {
            return Ok(());
        }
        match take_in(library, directory, &root, row, generation).await {
            Err(failure) if screenshots.is_live(generation) => {
                is_refused = true;
                screenshots.fail(directory, &failure);
            }
            _ => {}
        }
    }
    if !is_refused && screenshots.is_live(generation) {
        if let Some(watch) = screenshots.state.borrow_mut().watches.get_mut(directory) {
            watch.problem = None;
        }
    }
    Ok(())
}

/// The file's bytes, or `None` when it changed while it was looked at: the next scan tries again.
fn read_picture(path: &Path, row: &Row) -> io::Result<Option<Vec<u8>>> {
    let mut file: File = open_file(path)?;
    let is_same = |found: &Metadata| {
        Ok::<_, io::Error>(found.is_file() && signature(found, path)? == row.stamp)
    };
    if !is_same(&file.metadata()?)? {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    io::Read::by_ref(&mut file)
        .take(row.size)
        .read_to_end(&mut bytes)?;
    let is_whole = bytes.len() as u64 == row.size
        && is_same(&file.metadata()?)?
        && is_same(&fs::symlink_metadata(path)?)?;
    Ok(is_whole.then_some(bytes))
}

async fn take_in(
    library: &Rc<Library>,
    directory: &Path,
    root: &Path,
    row: Row,
    generation: u64,
) -> Result<(), Failure> {
    let screenshots = &library.screenshots;
    let (folder, accepted) = (directory.to_path_buf(), root.to_path_buf());
    let (row, bytes) = on_disk(move || {
        let bytes = read_picture(&folder.join(&row.name), &row)?;
        let is_there = fs::canonicalize(&folder)? == accepted;
        Ok((row, bytes.filter(|_| is_there)))
    })
    .await?;
    let Some(bytes) = bytes else {
        return Ok(());
    };
    if !screenshots.is_live(generation) {
        return Ok(());
    }
    // The library remembers the picture's hash together with its item, so losing the record
    // below cannot save the same one twice.
    let is_added = save_picture(library, json!({ "fileName": row.name }), bytes)
        .await
        .map_err(|failure| Failure::Said(failure.message.into_owned()))?;
    let mut next = screenshots.state.borrow().preferences.clone();
    for folder in &mut next.folders {
        if folder.directory == directory {
            folder.seen.insert(row.name.clone(), json!(row.stamp));
        }
    }
    persist(&screenshots.preferences_path, &next)?;
    let mut state = screenshots.state.borrow_mut();
    state.preferences = next;
    state.imported += u64::from(is_added);
    Ok(())
}

/// One change at a time: turn import on or off, add a folder, or remove one.
pub async fn configure(library: &Rc<Library>, change: &Value) -> Result<Value, String> {
    let screenshots = &library.screenshots;
    if screenshots.is_closed.get() {
        return Err("Screenshot importer is closed.".into());
    }
    if screenshots.is_changing.replace(true) {
        return Err("Screenshot settings are already changing.".into());
    }
    let changed = change_settings(screenshots, change).await;
    screenshots.is_changing.set(false);
    screenshots.changed.notify_one();
    changed.map(|()| screenshots.snapshot())
}

async fn change_settings(screenshots: &Screenshots, change: &Value) -> Result<(), String> {
    let named = |name: &str| {
        change[name]
            .as_str()
            .map(|path| resolve(Path::new(path)))
            .transpose()
            .map_err(|error| error.to_string())
    };
    let (add, remove) = (named("add")?, named("remove")?);
    let before = screenshots.state.borrow().preferences.clone();
    let is_listed = |directory: &Path| {
        before
            .folders
            .iter()
            .any(|folder| folder.directory == directory)
    };
    let enabled = change["enabled"].as_bool().unwrap_or(before.enabled);
    let adding = add.filter(|directory| !is_listed(directory));
    if adding.is_some() && before.folders.len() >= MAX_FOLDERS {
        return Err(format!(
            "Screenshot import watches at most {MAX_FOLDERS} folders."
        ));
    }
    if remove.as_deref().is_some_and(is_listed) && before.folders.len() == 1 {
        return Err("Keep at least one screenshots folder.".into());
    }
    let stays_on = enabled && before.enabled;
    let look = |directory: &Path| {
        let directory = directory.to_path_buf();
        on_disk(move || checkpoint(&directory))
    };
    // A folder added while on is read before anything stops, so one that cannot be read leaves the
    // others watching as they were.
    let fresh = match &adding {
        Some(directory) if stays_on => Some(look(directory).await.map_err(Failure::message)?),
        _ => None,
    };
    screenshots.halt();
    let _busy = screenshots.busy.lock().await;
    // Again, with what the scan that was running dealt with.
    let before = screenshots.state.borrow().preferences.clone();
    let mut watches: HashMap<PathBuf, Watch> = HashMap::new();
    let mut folders: Vec<Folder> = Vec::new();
    for folder in &before.folders {
        if Some(&folder.directory) == remove.as_ref() {
            continue;
        }
        let kept = screenshots
            .state
            .borrow_mut()
            .watches
            .remove(&folder.directory)
            .filter(|_| stays_on);
        watches.insert(folder.directory.clone(), kept.unwrap_or_default());
        folders.push(Folder {
            directory: folder.directory.clone(),
            seen: if stays_on {
                folder.seen.clone()
            } else {
                Seen::new()
            },
        });
    }
    if let Some(directory) = adding {
        let (root, seen) = fresh.map_or((None, Seen::new()), |(root, seen)| (Some(root), seen));
        let watch = Watch {
            root,
            ..Watch::default()
        };
        watches.insert(directory.clone(), watch);
        folders.push(Folder { directory, seen });
    }
    let mut unreadable = None;
    let saved = async {
        // Turning it on never takes in what a folder already held.
        if enabled && !stays_on {
            for folder in &mut folders {
                unreadable = Some(folder.directory.clone());
                let (root, seen) = look(&folder.directory).await?;
                folder.seen = seen;
                if let Some(watch) = watches.get_mut(&folder.directory) {
                    watch.root = Some(root);
                }
            }
        }
        unreadable = None;
        let next = Preferences { enabled, folders };
        persist(&screenshots.preferences_path, &next)?;
        Ok::<_, Failure>(next)
    }
    .await;
    let mut state = screenshots.state.borrow_mut();
    match saved {
        Ok(preferences) => {
            state.preferences = preferences;
            state.watches = watches;
            state.problem = None;
            drop(state);
            screenshots.watch();
            Ok(())
        }
        Err(failure) => {
            log::failed("auto-import could not be changed", &failure);
            // Off in this process even if it was on before.
            state.preferences = Preferences {
                enabled: false,
                ..before
            };
            state.problem = Some(match unreadable {
                Some(folder) => format!(
                    "Couldn’t read “{}”. Check it or remove it, then turn import on again.",
                    folder
                        .file_name()
                        .unwrap_or(folder.as_os_str())
                        .to_string_lossy()
                ),
                None if enabled => {
                    "Couldn’t change screenshot import. Check the folders and try again.".into()
                }
                None => {
                    "Screenshot import is off for this session, but Off could not be saved. It \
                    may resume after restart; check the preferences file permissions."
                        .into()
                }
            });
            Err(failure.message())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_between_two_shortest_numbers_is_written_as_javascript_does() {
        assert_eq!(
            as_script(1_798_152_296_169.0 + 0.156_25),
            "1798152296169.1562"
        );
        assert_eq!(as_script(1_798_152_296_169.0), "1798152296169");
        assert_eq!(as_script(-0.5), "-0.5");
    }
}
