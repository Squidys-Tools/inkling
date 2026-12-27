//! inkling from a terminal, and as an MCP server for AI tools. It asks the library's background
//! service and never opens the database itself. The app and `build/bin/inkling.cmd` start it
//! for the library's words in the `inkling` command.

mod mcp;
mod request;
mod service;
// Shared with the service, which uses the rest of each.
#[allow(dead_code)]
#[path = "../socket.rs"]
mod socket;
#[allow(dead_code)]
#[path = "../text.rs"]
mod text;
#[allow(dead_code)]
#[path = "../wire.rs"]
mod wire;

use base64::prelude::{Engine, BASE64_STANDARD};
use chrono::Local;
use request::{all_dated, dated, narrow, saved_at, Details};
use serde_json::{json, Value};
use service::Session;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;

/// inkling's own, which `tools/repo/companion.ts` builds this with.
pub const VERSION: &str = match option_env!("INKLING_VERSION") {
    Some(version) => version,
    None => "development",
};
const MOST_FILE_BYTES: u64 = 50 * 1024 * 1024;

const HELP: &str = r#"
  inkling search <words>      Find saved items.
  inkling list                The newest saved items.
  inkling get <id>            Everything about one item.
  inkling file <id>           Copy the file an item keeps into this folder.
  inkling spaces              Your Spaces.
  inkling add <link|file>     Save a link or a file.
  inkling add --note <text>   Save a note. "-" reads it from the input.
  inkling add --quote <text>  Save a quote, with --attribution and --url.
  inkling mcp                 Serve these to an AI tool over MCP.

    --kind <kind>             For search and list: only one kind, such as Article or Image.
    --space <name>            For search and list: only what is in one Space.
    --since, --until <date>   For search and list: by the day saved, like 2026-03-31.
    --limit <number>          At most 50.
    --cursor <cursor>         The next page of a list.
    --offset <number>         The next part of a long item's text.
    --title <title>           A title for what you add.
    --out <path>              Where "file" writes.
    --json                    Answer as JSON.
    --library-directory <dir> Another library than the one inkling opens.

Reading and saving are each off until you turn them on in inkling's Settings, under AI tools.
"#;

fn help() -> String {
    format!("inkling {VERSION}\n{HELP}")
}

/// A reader that closes early, as in `inkling list | head`, is not a failure.
fn write_out(text: &str) {
    let mut out = std::io::stdout().lock();
    if let Err(error) = out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        let is_closed = error.kind() == std::io::ErrorKind::BrokenPipe;
        std::process::exit(i32::from(!is_closed));
    }
}

/// Saved text often comes from web pages, and must not be able to drive the terminal.
fn printable(text: &str) -> String {
    let drives = |c: char| {
        (c.is_control() && c != '\n' && c != '\t')
            || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    text.replace(drives, "")
}

fn say(text: &str) {
    write_out(&format!("{}\n", printable(text)));
}

fn say_json(value: &Value) {
    let mut text = String::new();
    for c in format!("{value:#}").chars() {
        match c {
            '\u{7f}'..='\u{9f}' => text.push_str(&format!("\\u{:04x}", c as u32)),
            _ => text.push(c),
        }
    }
    write_out(&format!("{text}\n"));
}

const NARROWS: [&str; 5] = ["kind", "space", "since", "until", "limit"];

/// What each command reads besides `--json` and `--library-directory`. Another option is a
/// mistake, and a command that ran without it would look as if it had done what was asked.
fn takes(command: &str) -> Option<Vec<&'static str>> {
    Some(match command {
        "search" => NARROWS.to_vec(),
        "list" => [&NARROWS[..], &["cursor"]].concat(),
        "get" => vec!["offset"],
        "file" => vec!["out"],
        "add" => vec!["title", "note", "quote", "attribution", "url"],
        "spaces" | "mcp" => vec![],
        _ => return None,
    })
}

#[derive(Default)]
struct Arguments {
    words: Vec<String>,
    values: HashMap<String, String>,
}

impl Arguments {
    fn parse(mut given: impl Iterator<Item = String>) -> Result<Self, String> {
        const FLAGS: [&str; 3] = ["json", "help", "version"];
        const VALUED: [&str; 13] = [
            "kind",
            "space",
            "since",
            "until",
            "limit",
            "cursor",
            "offset",
            "title",
            "note",
            "quote",
            "attribution",
            "url",
            "out",
        ];
        let mut arguments = Arguments::default();
        while let Some(argument) = given.next() {
            let option = match argument.as_str() {
                "-h" => "help",
                "-v" => "version",
                "--" => {
                    arguments.words.extend(given);
                    break;
                }
                other => match other.strip_prefix("--") {
                    Some(option) => option,
                    None if other.len() > 1 && other.starts_with('-') => {
                        return Err(format!("There is no option {other}."))
                    }
                    None => {
                        arguments.words.push(argument);
                        continue;
                    }
                },
            };
            let (name, value) = match option.split_once('=') {
                Some((name, value)) => (name, Some(value.to_string())),
                None => (option, None),
            };
            let value = if FLAGS.contains(&name) {
                if value.is_some() {
                    return Err(format!("--{name} takes no value."));
                }
                String::new()
            } else if VALUED.contains(&name) || name == "library-directory" {
                match value.or_else(|| given.next()) {
                    // Most likely the next option, after a value that was forgotten.
                    Some(next) if !option.contains('=') && next.len() > 1 && next.starts_with('-') => {
                        return Err(format!(
                            "--{name} needs a value. Write one that starts with a dash as --{name}={next}"
                        ))
                    }
                    Some(value) => value,
                    None => return Err(format!("--{name} needs a value.")),
                }
            } else {
                return Err(format!("There is no option --{name}."));
            };
            arguments.values.insert(name.to_string(), value);
        }
        Ok(arguments)
    }

    fn has(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    fn count(&self, name: &str) -> Result<Option<u64>, String> {
        let Some(value) = self.value(name) else {
            return Ok(None);
        };
        match value.parse() {
            Ok(count) if !value.starts_with('+') => Ok(Some(count)),
            _ => Err(format!("--{name} takes a number.")),
        }
    }
}

/// One argument as typed into this computer's shell, so a path or a name arrives as it is.
fn shell_word(value: &str) -> String {
    let is_plain = |c: char| {
        c.is_ascii_alphanumeric()
            || "_./:=-".contains(c)
            // A backslash is a path on Windows, and an escape elsewhere.
            || (cfg!(windows) && c == '\\')
    };
    if !value.is_empty() && value.chars().all(is_plain) {
        return value.to_string();
    }
    // sh takes everything between single quotes literally.
    if !cfg!(windows) {
        return format!("'{}'", value.replace('\'', r"'\''"));
    }
    // Command Prompt knows only double quotes. A value that PowerShell would change inside them,
    // or that holds one, gets PowerShell's literal quotes.
    if value.contains(['$', '`', '"']) {
        format!("'{}'", value.replace('\'', "''"))
    } else {
        format!("\"{value}\"")
    }
}

/// Where the app's own program is. A Mac app keeps that beside its resources, others above them.
fn app_folder(resources: &Path) -> Option<PathBuf> {
    let above = resources.parent()?;
    Some(if cfg!(target_os = "macos") {
        above.join("MacOS")
    } else {
        above.to_path_buf()
    })
}

/// The library the installed app opens, unless another is named. As `libraryDirectory` in
/// `apps/desktop/src/data-directory.ts`.
fn library_directory(named: Option<&str>) -> Result<PathBuf, String> {
    let no_folder = || "There is no folder for inkling's library. Pass --library-directory.";
    if std::env::var_os("INKLING_PORTABLE").is_some_and(|portable| portable == "1") {
        let image = std::env::var_os("APPIMAGE").filter(|image| !image.is_empty());
        let app = match image {
            Some(image) => Path::new(&image).parent().map(Path::to_path_buf),
            None => service::resources().and_then(|resources| app_folder(&resources)),
        };
        return Ok(app.ok_or_else(no_folder)?.join("data"));
    }
    if let Some(named) = named {
        return socket::resolve(Path::new(named)).map_err(|error| error.to_string());
    }
    let folder = |variable: &str| {
        let folder = std::env::var_os(variable).filter(|folder| !folder.is_empty());
        folder.map(PathBuf::from)
    };
    let home = std::env::home_dir();
    let data = if cfg!(windows) {
        folder("APPDATA").or_else(|| home.map(|home| home.join("AppData").join("Roaming")))
    } else if cfg!(target_os = "macos") {
        home.map(|home| home.join("Library/Application Support"))
    } else {
        folder("XDG_CONFIG_HOME").or_else(|| home.map(|home| home.join(".config")))
    };
    Ok(data.ok_or_else(no_folder)?.join("com.inkling.library"))
}

fn text_of<'a>(value: &'a Value, name: &str) -> &'a str {
    value[name].as_str().unwrap_or_default()
}

fn title_of(item: &Value) -> String {
    match text_of(item, "title") {
        "" => "(untitled)".into(),
        title => title.replace('\n', " "),
    }
}

fn print_list(items: &Value) {
    let items = items.as_array().map_or(&[][..], Vec::as_slice);
    if items.is_empty() {
        say("Nothing found.");
    }
    for item in items {
        let saved = saved_at(item).with_timezone(&Local).format("%Y-%m-%d");
        let (id, kind) = (text_of(item, "id"), text_of(item, "kind"));
        say(&format!("{id}  {kind}  {saved}  {}", title_of(item)));
        let excerpt = || {
            let excerpt = text_of(item, "excerpt").replace('\n', " ");
            excerpt.chars().take(100).collect()
        };
        let detail = item["url"].as_str().map_or_else(excerpt, String::from);
        if !detail.is_empty() {
            say(&format!("    {detail}"));
        }
    }
}

fn print_item(item: &Value, library: &str) {
    let saved = saved_at(item).with_timezone(&Local);
    let id = text_of(item, "id");
    say(&title_of(item));
    say(&format!(
        "{}, saved {}",
        text_of(item, "kind"),
        saved.format("%Y-%m-%d %H:%M")
    ));
    if let Some(url) = item["url"].as_str() {
        say(url);
    }
    if let Some(attribution) = item["attribution"].as_str().filter(|text| !text.is_empty()) {
        say(&format!("By {attribution}"));
    }
    let spaces = item["spaces"].as_array().into_iter().flatten();
    let spaces: Vec<_> = spaces.filter_map(Value::as_str).collect();
    if !spaces.is_empty() {
        say(&format!("In {}", spaces.join(", ")));
    }
    if let Some(name) = item["file"]["name"].as_str() {
        say(&format!(
            "File: {name} (copy it with: inkling file {id}{library})"
        ));
    }
    if !text_of(item, "note").is_empty() {
        say(&format!("\nYour note:\n{}", text_of(item, "note")));
    }
    if !text_of(item, "text").is_empty() {
        say(&format!("\n{}", text_of(item, "text")));
    }
    if let Some(next) = item["nextTextOffset"].as_u64() {
        say(&format!(
            "\nMore: inkling get {id} --offset {next}{library}"
        ));
    }
}

/// `-` reads the words from the input.
fn words(value: &str) -> Result<String, String> {
    if value != "-" {
        return Ok(value.to_string());
    }
    let mut bytes = Vec::new();
    std::io::stdin()
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read the input: {error}"))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn is_link(target: &str) -> bool {
    let scheme = target.split_once("://").map(|(scheme, _)| scheme);
    scheme.is_some_and(|scheme| {
        ["http", "https"]
            .iter()
            .any(|web| scheme.eq_ignore_ascii_case(web))
    })
}

async fn add(
    session: &Rc<Session>,
    given: &Arguments,
    targets: &[String],
) -> Result<Value, String> {
    let (note, quote) = (given.value("note"), given.value("quote"));
    let details = Details {
        title: given.value("title"),
        attribution: given.value("attribution"),
        source: given.value("url"),
    };
    let target = match (note, quote, targets) {
        (Some(note), None, []) => {
            details.check("note")?;
            let request = json!({ "text": words(note)?, "title": details.title });
            return session.call("agentSaveNote", request).await;
        }
        (None, Some(quote), []) => {
            details.check("quote")?;
            let request = json!({
                "text": words(quote)?, "attribution": details.attribution, "url": details.source,
            });
            return session.call("agentSaveQuote", request).await;
        }
        (None, None, [target]) => target,
        _ => return Err("Add one thing: a link, a file, --note or --quote.".into()),
    };
    if !is_link(target) {
        let path = Path::new(target);
        let found = std::fs::metadata(path).ok();
        if let Some(file) = found.as_ref().filter(|found| found.is_file()) {
            details.check("file")?;
            if file.len() > MOST_FILE_BYTES {
                return Err("That file is over the 50 MB limit.".into());
            }
            let bytes =
                std::fs::read(path).map_err(|error| format!("Could not read {target}: {error}"))?;
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let request = json!({ "fileName": name, "bytes": BASE64_STANDARD.encode(bytes) });
            return session.call("agentSaveFile", request).await;
        }
        if found.is_some() || target.starts_with(['.', '~', '/', '\\']) {
            return Err(format!("There is no file {target}."));
        }
    }
    details.check("link")?;
    let request = json!({ "url": target, "title": details.title });
    session.call("agentSaveLink", request).await
}

fn write_file(file: &Value, out: Option<&str>) -> Result<PathBuf, String> {
    // Only its name: whatever else the library calls it must not choose the folder.
    let name = Path::new(text_of(file, "fileName"))
        .file_name()
        .ok_or("That file has no name.")?;
    let path = match out.map(Path::new) {
        Some(folder) if folder.is_dir() => folder.join(name),
        Some(path) => path.to_path_buf(),
        None => PathBuf::from(name),
    };
    let path = socket::resolve(&path).map_err(|error| error.to_string())?;
    let bytes = BASE64_STANDARD
        .decode(text_of(file, "bytes"))
        .map_err(|error| error.to_string())?;
    std::fs::File::create_new(&path)
        .and_then(|mut file| file.write_all(&bytes))
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::AlreadyExists => format!(
                "{} is already there. Pass --out to write somewhere else.",
                path.display()
            ),
            _ => format!("Could not write {}: {error}", path.display()),
        })?;
    Ok(path)
}

async fn run(command: &str, rest: &[String], given: &Arguments) -> Result<(), String> {
    let directory = library_directory(given.value("library-directory"))?;
    // What a command printed for the user to run next needs, to ask the same library.
    let library = if given.has("library-directory") {
        let named = shell_word(&directory.to_string_lossy());
        format!(" --library-directory {named}")
    } else {
        String::new()
    };
    let session = &Session::new(directory);
    let is_json = given.has("json");
    let no_words = || match rest {
        [] => Ok(()),
        _ => Err(format!("inkling {command} takes no arguments.")),
    };
    let id = || match rest {
        [id] => Ok(id.as_str()),
        _ => Err(format!("Use: inkling {command} <id>")),
    };
    let filter = |name: &str| {
        let value = given.value(name).filter(|value| !value.is_empty());
        value.map(String::from)
    };
    match command {
        "search" => {
            let query = rest.join(" ");
            if query.trim().is_empty() {
                return Err("Use: inkling search <words>".into());
            }
            let mut request = json!({ "query": query, "limit": given.count("limit")? });
            narrow(session, &mut request, filter).await?;
            let found = session.call("agentSearch", request).await?;
            if is_json {
                say_json(&all_dated(found));
            } else {
                print_list(&found["items"]);
            }
        }
        "list" => {
            no_words()?;
            let mut request =
                json!({ "cursor": given.value("cursor"), "limit": given.count("limit")? });
            narrow(session, &mut request, filter).await?;
            let page = session.call("agentList", request).await?;
            if is_json {
                say_json(&all_dated(page));
                return Ok(());
            }
            print_list(&page["items"]);
            if let Some(next) = page["next"].as_str() {
                // The next page is of the same list only when it is narrowed the same way.
                let narrowed: String = NARROWS
                    .iter()
                    .filter_map(|name| Some((name, given.value(name)?)))
                    .map(|(name, value)| format!(" --{name} {}", shell_word(value)))
                    .collect();
                say(&format!(
                    "\nMore: inkling list{narrowed} --cursor {next}{library}"
                ));
            }
        }
        "get" => {
            let request = json!({ "id": id()?, "textOffset": given.count("offset")? });
            let item = session.call("agentItem", request).await?;
            if is_json {
                say_json(&dated(item));
            } else {
                print_item(&item, &library);
            }
        }
        "file" => {
            let file = session.call("agentFile", json!({ "id": id()? })).await?;
            let path = write_file(&file, given.value("out"))?;
            if is_json {
                say_json(&json!({ "path": path.to_string_lossy() }));
            } else {
                say(&path.to_string_lossy());
            }
        }
        "spaces" => {
            no_words()?;
            let spaces = session.call("agentSpaces", json!({})).await?;
            if is_json {
                say_json(&json!({ "spaces": spaces }));
                return Ok(());
            }
            let spaces = spaces.as_array().map_or(&[][..], Vec::as_slice);
            if spaces.is_empty() {
                say("You have no Spaces.");
            }
            for space in spaces {
                let count = match space["itemCount"].as_u64() {
                    Some(count) => count.to_string(),
                    None => "(Smart Space)".into(),
                };
                let (id, name) = (text_of(space, "id"), text_of(space, "name"));
                say(&format!("{id}  {name}  {count}"));
            }
        }
        "add" => {
            let saved = add(session, given, rest).await?;
            if is_json {
                say_json(&saved);
                return Ok(());
            }
            let status = match text_of(&saved, "status") {
                "existing" => "Already saved",
                "restored" => "Brought back from the Trash",
                _ => "Saved",
            };
            say(&format!("{status}: {}", text_of(&saved, "id")));
        }
        _ => {
            no_words()?;
            mcp::serve(session.clone()).await;
        }
    }
    Ok(())
}

fn command() -> Result<(), String> {
    let given = std::env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned());
    let given = Arguments::parse(given)?;
    if given.has("version") {
        say(&format!("inkling {VERSION}"));
        return Ok(());
    }
    let (command, rest) = match given.words.split_first() {
        Some((command, rest)) if command != "help" && !given.has("help") => (command, rest),
        _ => {
            say(&help());
            return Ok(());
        }
    };
    let takes = takes(command).ok_or_else(help)?;
    let is_stray = |name: &&String| {
        !["json", "library-directory"].contains(&name.as_str()) && !takes.contains(&name.as_str())
    };
    if let Some(stray) = given.values.keys().find(is_stray) {
        return Err(format!("inkling {command} does not take --{stray}."));
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let tasks = tokio::task::LocalSet::new();
    tasks.block_on(&runtime, run(command, rest, &given))
}

fn main() -> ExitCode {
    match command() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            let _ = writeln!(std::io::stderr(), "{}", printable(&message));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(given: &[&str]) -> Result<Arguments, String> {
        Arguments::parse(given.iter().map(ToString::to_string))
    }

    #[test]
    fn a_value_that_was_forgotten_is_not_taken_from_the_next_option() {
        assert!(parse(&["list", "--kind", "--json"]).is_err());
        assert!(parse(&["list", "--limit"]).is_err());
        assert!(parse(&["list", "--nothing"]).is_err());
        let given = parse(&["add", "--note=-5 degrees", "--title", "-", "--", "--a"]).unwrap();
        assert_eq!(given.value("note"), Some("-5 degrees"));
        assert_eq!(given.value("title"), Some("-"));
        assert_eq!(given.words, ["add", "--a"]);
    }

    #[test]
    fn a_portable_library_is_beside_the_app() {
        let (resources, app) = if cfg!(target_os = "macos") {
            (
                "/inkling.app/Contents/Resources",
                "/inkling.app/Contents/MacOS",
            )
        } else {
            ("/inkling/resources", "/inkling")
        };
        assert_eq!(app_folder(Path::new(resources)), Some(app.into()));
    }

    #[test]
    fn a_word_reaches_the_shell_as_it_is() {
        assert_eq!(shell_word("/a/b-c.d"), "/a/b-c.d");
        let quoted = if cfg!(windows) {
            "\"it's\""
        } else {
            r"'it'\''s'"
        };
        assert_eq!(shell_word("it's"), quoted);
    }

    #[test]
    fn saved_text_cannot_drive_the_terminal() {
        assert_eq!(printable("a\u{1b}[2J\tb\r\n\u{202e}c\u{9b}"), "a[2J\tb\nc");
    }
}
