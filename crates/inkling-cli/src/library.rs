//! The commands that read from or save to the library. Each asks Settings first,
//! the same switches the MCP server obeys.

use inkling_core::{LibraryPaths, parse_safe_http_url};
use inkling_db::LibraryDb;
use inkling_jobs::files::{MAX_FILE_BYTES, NewFile, save_file};
use inkling_protocol::CapturedItem;
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput, CreateQuoteInput};
use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// What `add` was given. Exactly one of a link or file, a note, or a quote.
#[derive(Debug, Default, clap::Args)]
pub(crate) struct AddArgs {
    /// A link or a file to save.
    #[arg(conflicts_with_all = ["url", "text", "quote"])]
    pub target: Option<String>,
    /// A link to save; with `--quote`, where the words were found.
    #[arg(long, conflicts_with = "text")]
    pub url: Option<String>,
    /// A title for a link or a note.
    #[arg(long, conflicts_with = "quote")]
    pub title: Option<String>,
    /// A note to save. `-` reads it from the input.
    #[arg(long, visible_alias = "note", conflicts_with = "quote")]
    pub text: Option<String>,
    /// A quote to save. `-` reads it from the input.
    #[arg(long)]
    pub quote: Option<String>,
    /// Who said the quote.
    #[arg(long, requires = "quote")]
    pub attribution: Option<String>,
}

fn or_input(value: String) -> io::Result<String> {
    if value != "-" {
        return Ok(value);
    }
    let mut text = String::new();
    io::stdin().read_to_string(&mut text)?;
    Ok(text)
}

fn is_link(target: &str) -> bool {
    let lower = target.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

async fn add_link(
    db: &LibraryDb,
    link: &str,
    title: Option<String>,
) -> Result<CapturedItem, Box<dyn Error>> {
    Ok(db
        .capture_url(CaptureUrlInput {
            source_url: parse_safe_http_url(link)?.into(),
            capture_source: Some("cli".to_owned()),
            title,
        })
        .await?)
}

async fn add_file(
    db: &LibraryDb,
    paths: &LibraryPaths,
    path: &Path,
) -> Result<CapturedItem, Box<dyn Error>> {
    let shown = path.display();
    let info = fs::metadata(path).map_err(|e| format!("cannot read {shown}: {e}"))?;
    if !info.is_file() {
        return Err(format!("{shown} is not a file").into());
    }
    // Checked before reading, so a huge file is never loaded.
    if info.len() > MAX_FILE_BYTES as u64 {
        return Err(format!("{shown} is larger than the 50 MB limit").into());
    }
    let bytes = fs::read(path)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    Ok(save_file(
        db,
        paths,
        NewFile {
            name: &name,
            bytes: &bytes,
            ..Default::default()
        },
    )
    .await?)
}

pub(crate) async fn add(
    db: &LibraryDb,
    paths: &LibraryPaths,
    args: AddArgs,
) -> Result<CapturedItem, Box<dyn Error>> {
    if let Some(quote) = args.quote {
        let body = or_input(quote)?;
        if body.trim().is_empty() {
            return Err("the quote is empty".into());
        }
        let source_url = match args.url {
            Some(link) => Some(parse_safe_http_url(&link)?.into()),
            None => None,
        };
        return Ok(db
            .create_quote(CreateQuoteInput {
                body,
                attribution: args.attribution,
                source_url,
                metadata: None,
                sample: None,
            })
            .await?);
    }
    if let Some(link) = args.url {
        return add_link(db, &link, args.title).await;
    }
    if let Some(target) = args.target {
        if is_link(&target) {
            return add_link(db, &target, args.title).await;
        }
        if args.title.is_some() {
            return Err(
                "a file is saved under its own name; --title is for links and notes".into(),
            );
        }
        return add_file(db, paths, Path::new(&target)).await;
    }
    let body = or_input(args.text.unwrap_or_default())?;
    if body.trim().is_empty() && args.title.is_none() {
        return Err("nothing to add: give a link, a file, --note or --quote".into());
    }
    Ok(db
        .create_note(CreateNoteInput {
            title: args.title,
            body,
            metadata: None,
            sample: None,
        })
        .await?)
}

/// Copies an item's file to `out`, or into the current folder under its own name.
/// A file already there is left alone.
pub(crate) fn copy_out(source: &Path, out: Option<PathBuf>) -> Result<PathBuf, Box<dyn Error>> {
    let name = source.file_name().ok_or("the item's file has no name")?;
    let target = match out {
        Some(folder) if folder.is_dir() => folder.join(name),
        Some(path) => path,
        None => PathBuf::from(name),
    };
    let mut from = File::open(source)?;
    let mut to = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(|e| format!("cannot write {}: {e}", target.display()))?;
    io::copy(&mut from, &mut to)?;
    Ok(target)
}
