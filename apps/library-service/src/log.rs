//! inkling's log, as `packages/rpc-electron/src/log-file.ts` writes it. The log is made to be
//! shared, so it never holds what a person keeps in inkling: events and fields are the code's own
//! words, and an error's message goes through `scrub`.

use chrono::{DateTime, Local};
use fancy_regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

const MAX_BYTES: u64 = 2 * 1024 * 1024;
const KEPT: usize = 2;
/// A loop that fails on every turn must not push everything else out of the log.
const RECORDS_PER_MINUTE: usize = 300;

/// The app sets this for the processes it starts: when inkling started, in ms since the epoch.
pub const STARTED: &str = "INKLING_LOG_STARTED";

struct Log {
    /// Where records go for the app to write, and whether one is connected.
    app: UnboundedSender<(String, Value)>,
    is_handed_over: bool,
    directory: PathBuf,
    /// Each line goes to the terminal too.
    is_echoed: bool,
    file: Option<(File, u64)>,
    recent: HashMap<String, (Instant, usize)>,
}

static LOG: Mutex<Option<Log>> = Mutex::new(None);

fn with_log(use_it: impl FnOnce(&mut Log)) {
    if let Some(log) = &mut *LOG.lock().unwrap_or_else(|held| held.into_inner()) {
        use_it(log);
    }
}

/// Starts the log, and returns the records that the app is to write while one is connected: only
/// one process writes the file at a time.
pub fn open(directory: &Path) -> UnboundedReceiver<(String, Value)> {
    let (app, records) = unbounded_channel();
    let log = Log::new(directory, app);
    *LOG.lock().unwrap_or_else(|held| held.into_inner()) = Some(log);
    records
}

pub fn echo() {
    with_log(|log| log.is_echoed = true);
}

/// Whether the last run in this log closed, or `None` when there was none. Ask before this run
/// writes.
pub fn last_run_closed(directory: &Path) -> Option<bool> {
    const LAST_WORDS: u64 = 16 * 1024;
    let mut file = File::open(directory.join("inkling.log")).ok()?;
    let size = file.metadata().ok().filter(|file| file.len() > 0)?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(LAST_WORDS)))
        .ok()?;
    let mut end = Vec::new();
    file.read_to_end(&mut end).ok()?;
    let end = String::from_utf8_lossy(&end);
    Some(end.rfind("  inkling closed  ") > end.rfind("  inkling started  "))
}

pub fn hand_over() {
    with_log(|log| {
        log.is_handed_over = true;
        log.file = None;
    });
}

pub fn take_back() {
    with_log(|log| log.is_handed_over = false);
}

/// Ends the records handed to the app. Any later one is written here.
pub fn finish() {
    with_log(|log| {
        log.is_handed_over = false;
        log.app = unbounded_channel().0;
    });
}

/// Milliseconds since inkling started, for the steps of starting up.
pub fn since_start() -> Option<i64> {
    let started: i64 = std::env::var(STARTED).ok()?.parse().ok()?;
    Some(crate::writes::now() - started)
}

/// What a failure may say. One with a code names the file it failed on, so only the code stays.
pub trait Described {
    fn described(&self) -> Value;
}

impl Described for io::Error {
    fn described(&self) -> Value {
        json!({ "name": "Error", "code": format!("{:?}", self.kind()) })
    }
}

impl Described for str {
    fn described(&self) -> Value {
        json!({ "name": "Error", "message": scrub(self) })
    }
}

impl Described for String {
    fn described(&self) -> Value {
        self.as_str().described()
    }
}

pub fn info(event: &str, fields: Value) {
    record("info", event, fields, None);
}

pub fn warn(event: &str, fields: Value) {
    record("warn", event, fields, None);
}

/// Something that went wrong and is worked around.
pub fn failed(event: &str, error: &(impl Described + ?Sized)) {
    record("warn", event, json!({}), Some(error.described()));
}

pub fn error(event: &str, error: &(impl Described + ?Sized)) {
    record("error", event, json!({}), Some(error.described()));
}

fn record(level: &str, event: &str, fields: Value, error: Option<Value>) {
    let mut record = json!({
        "time": crate::writes::now(),
        "level": level,
        "event": event,
        "fields": fields,
    });
    if let Some(error) = error {
        record["error"] = error;
    }
    write("library", &record);
}

pub fn write(source: &str, record: &Value) {
    with_log(|log| {
        let is_sent =
            log.is_handed_over && log.app.send((source.to_string(), record.clone())).is_ok();
        if !is_sent {
            log.write(source, record);
        }
    });
}

/// Whoever writes it otherwise did not.
pub fn write_here(source: &str, record: &Value) {
    with_log(|log| log.write(source, record));
}

impl Log {
    fn new(directory: &Path, app: UnboundedSender<(String, Value)>) -> Self {
        Log {
            app,
            is_handed_over: false,
            directory: directory.to_path_buf(),
            is_echoed: false,
            file: None,
            recent: HashMap::new(),
        }
    }

    fn write(&mut self, source: &str, record: &Value) {
        let (since, count) = self
            .recent
            .entry(source.to_string())
            .or_insert_with(|| (Instant::now(), 0));
        let mut skipped = 0;
        if since.elapsed() >= Duration::from_secs(60) {
            skipped = count.saturating_sub(RECORDS_PER_MINUTE);
            (*since, *count) = (Instant::now(), 0);
        }
        *count += 1;
        if *count > RECORDS_PER_MINUTE {
            return;
        }
        let mut text = String::new();
        if skipped > 0 {
            let missing = json!({
                "level": "warn", "event": "skipped", "fields": { "skipped": skipped },
            });
            text += &line(source, &missing);
        }
        text += &line(source, record);
        if self.is_echoed {
            let _ = io::stderr().write_all(text.as_bytes());
        }
        // A full disk or a folder that cannot be written must not stop the service.
        let _ = self.append(&text);
    }

    fn path(&self, index: usize) -> PathBuf {
        self.directory.join(match index {
            0 => "inkling.log".to_string(),
            index => format!("inkling.{index}.log"),
        })
    }

    fn append(&mut self, text: &str) -> io::Result<()> {
        if self.file.is_none() {
            fs::create_dir_all(&self.directory)?;
            self.file = Some(self.append_to()?);
        }
        let size = self.file.as_ref().map_or(0, |(_, size)| *size);
        if size > 0 && size + text.len() as u64 > MAX_BYTES {
            self.file = None;
            for index in (0..KEPT).rev() {
                let _ = fs::rename(self.path(index), self.path(index + 1));
            }
            let (file, left) = self.append_to()?;
            // Another program holds the file on Windows; start it over so it still cannot grow.
            if left > 0 {
                file.set_len(0)?;
            }
            self.file = Some((file, 0));
        }
        if let Some((file, size)) = &mut self.file {
            file.write_all(text.as_bytes())?;
            *size += text.len() as u64;
        }
        Ok(())
    }

    fn append_to(&self) -> io::Result<(File, u64)> {
        let mut options = OpenOptions::new();
        options.append(true).create(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(self.path(0))?;
        let size = file.metadata()?.len();
        Ok((file, size))
    }
}

fn plain(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_string)
}

/// One record as a person reads it: a line, then its error's calls and causes indented below.
fn line(source: &str, record: &Value) -> String {
    let at = record["time"]
        .as_i64()
        .and_then(DateTime::from_timestamp_millis)
        .map_or_else(Local::now, |time| time.with_timezone(&Local));
    let mut first = format!(
        "{}  {:<5}  {source:<7}  {}",
        at.format("%Y-%m-%d %H:%M:%S%.3f"),
        plain(&record["level"]),
        plain(&record["event"]),
    );
    for (name, value) in record["fields"].as_object().into_iter().flatten() {
        if !value.is_null() {
            let unit = match name.as_str() {
                "at" | "took" | "cpu" => "ms",
                _ => "",
            };
            let _ = write!(first, "  {name}={}{unit}", plain(value));
        }
    }
    let mut lines = vec![first];
    let (mut error, mut lead) = (&record["error"], "");
    while error.is_object() {
        let code = error["code"].as_str().map(|code| format!("({code})"));
        let said = [
            error["name"].as_str(),
            code.as_deref(),
            error["message"].as_str(),
        ];
        let said: Vec<_> = said
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect();
        lines.push(format!("    {lead}{}", said.join(" ")));
        for call in error["stack"].as_array().into_iter().flatten() {
            lines.push(format!("      at {}", plain(call)));
        }
        (error, lead) = (&error["cause"], "caused by ");
    }
    // No record may start a line of its own: a newline from outside would forge one.
    lines
        .iter()
        .map(|line| line.replace(char::is_control, " ") + "\n")
        .collect()
}

const HIDDEN: &str = "…";
const LONGEST_MESSAGE: usize = 300;
/// Far past any real message.
const LONGEST_READ: usize = 10_000;

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("a valid pattern")
}

static OPEN_QUOTE: LazyLock<Regex> = LazyLock::new(|| pattern("(?<![\\p{L}0-9])[\"'`“‘«]"));
static LINK: LazyLock<Regex> = LazyLock::new(|| pattern("(?i)://|^(?:data|blob|mailto):"));
static PATH: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i)(?:(?<![\p{L}0-9])[a-z]:[\\/]|\\\\|(?<![^\s(=:,])~?/(?=\S)).*$")
});
static NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"[\p{L}0-9_]\.\p{L}"));
static KEY: LazyLock<Regex> = LazyLock::new(|| pattern(r"[\p{L}0-9_-]{24}"));

fn first_match(pattern: &Regex, text: &str) -> Option<usize> {
    // A pattern that gives up has found something too odd to print.
    pattern
        .find(text)
        .map_or(Some(0), |found| found.map(|found| found.start()))
}

fn hide_words(text: &str, holds: &Regex) -> String {
    text.split(' ')
        .map(|word| {
            if first_match(holds, word).is_some() {
                HIDDEN
            } else {
                word
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `text` with everything that could be a person's own words, links or files taken out: `scrub`
/// in `packages/rpc-electron/src/log-text.ts`.
fn scrub(text: &str) -> String {
    let read: String = text.chars().take(LONGEST_READ).collect();
    // Messages quote what they failed on, and the quoted text can hold quotes of its own, so
    // everything from the first opening quote to the last closing one goes.
    let unquoted = match first_match(&OPEN_QUOTE, &read) {
        None => read.clone(),
        Some(start) => {
            let rest = read
                .char_indices()
                .rfind(|(_, c)| "\"'`”’»".contains(*c))
                .filter(|(end, _)| *end > start && read.len() == text.len())
                .map_or("", |(end, c)| &read[end + c.len_utf8()..]);
            format!("{}{HIDDEN}{rest}", &read[..start])
        }
    };
    let line = unquoted
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let mut shown = hide_words(&line, &LINK);
    // A path can hold spaces, so nothing says where it ends.
    if let Some(start) = first_match(&PATH, &shown) {
        shown.truncate(start);
        shown += HIDDEN;
    }
    // Hosts, file names and addresses, then keys, tokens and ids.
    let shown = hide_words(&hide_words(&shown, &NAME), &KEY);
    if shown.chars().count() > LONGEST_MESSAGE {
        return shown.chars().take(LONGEST_MESSAGE).collect::<String>() + HIDDEN;
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_a_person_keeps_is_printed() {
        for (said, shown) in [
            (
                "near \"my \"secret\" note\": syntax error",
                "near …: syntax error",
            ),
            (
                "could not open /home/me/My Library/a b.pdf",
                "could not open …",
            ),
            (
                "could not open C:\\Users\\me\\a.pdf again",
                "could not open …",
            ),
            (
                "the image at https://example.com/a?b=c is gone",
                "the image at … is gone",
            ),
            ("no answer from example.com today", "no answer from … today"),
            ("it's not there", "it's not there"),
            ("bad key 0123456789abcdef01234567", "bad key …"),
            ("one\ntwo", "one two"),
        ] {
            assert_eq!(scrub(said), shown);
        }
        assert_eq!(scrub(&"a ".repeat(400)).chars().count(), 301);
    }

    #[test]
    fn the_log_stays_within_its_size_and_a_record_is_one_line() {
        let folder = std::env::temp_dir().join(format!("inkling-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let mut log = Log::new(&folder, unbounded_channel().0);
        let forged =
            json!({ "level": "warn", "event": "a\n2026-12-21 b", "fields": { "took": 3 } });
        log.write("worker", &forged);
        let text = fs::read_to_string(folder.join("inkling.log")).unwrap();
        assert!(
            text.ends_with("  warn   worker   a 2026-12-21 b  took=3ms\n"),
            "{text}"
        );
        for letter in ["a", "b", "c", "d"] {
            log.append(&letter.repeat(1_500_000)).unwrap();
        }
        let first = |name: &str| fs::read(folder.join(name)).unwrap()[0];
        assert_eq!(first("inkling.log"), b'd');
        assert_eq!(first("inkling.1.log"), b'c');
        assert_eq!(first("inkling.2.log"), b'b');
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 3);
        for _ in 0..1_000 {
            log.write("page", &forged);
        }
        drop(log);
        let text = fs::read_to_string(folder.join("inkling.log")).unwrap();
        assert_eq!(text.lines().count(), 300);
        fs::remove_dir_all(folder).unwrap();
    }
}
