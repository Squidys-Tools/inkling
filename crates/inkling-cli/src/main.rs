//! `inkling-command` CLI and official `rmcp` stdio MCP server built with `clap` v4 and `SeaORM`.

mod library;
mod triage;

use clap::{Args, Parser, Subcommand};
use inkling_ai::{Embedder, NomicEmbedder};
use inkling_core::{LibraryPaths, default_library_dir};
use inkling_db::LibraryDb;
use inkling_mcp::InklingMcpServer;
use inkling_mcp::params::{GetItemParams, ListParams, Narrow};
use library::{AddArgs, add, copy_out};
use rmcp::ServiceExt;
use rmcp::handler::server::wrapper::Parameters;
use std::fmt::Write as _;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use triage::{TriageArgs, triage};

const STDOUT_BUF_CAPACITY: usize = 16 * 1024;

fn write_pretty_json_buffered<W, F>(
    writer: W,
    serialize: F,
) -> Result<(), Box<dyn std::error::Error>>
where
    W: Write,
    F: FnOnce(&mut BufWriter<W>) -> Result<(), serde_json::Error>,
{
    let mut out = BufWriter::with_capacity(STDOUT_BUF_CAPACITY, writer);
    serialize(&mut out)?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}

/// Saved text often comes from web pages and must not be able to drive the
/// terminal. JSON already escapes the lower control characters; this does the rest.
fn terminal_safe(json: &str) -> String {
    let mut safe = String::with_capacity(json.len());
    for c in json.chars() {
        match c {
            '\u{7f}'..='\u{9f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {
                let _ = write!(safe, "\\u{:04x}", u32::from(c));
            }
            _ => safe.push(c),
        }
    }
    safe
}

fn print_json<T: serde::Serialize>(value: &T) -> Result<(), Box<dyn std::error::Error>> {
    let json = terminal_safe(&serde_json::to_string_pretty(value)?);
    write_pretty_json_buffered(io::stdout().lock(), |w| {
        // A failed write surfaces at the flush that follows.
        let _ = w.write_all(json.as_bytes());
        Ok(())
    })
}

/// Prints what an MCP tool answered, laid out like the other commands.
fn print_answer(answer: Result<String, rmcp::ErrorData>) -> Result<(), Box<dyn std::error::Error>> {
    let answer = answer.map_err(|e| e.message.into_owned())?;
    print_json(&serde_json::from_str::<serde_json::Value>(&answer)?)
}

fn validate_server_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("server URL must not be empty".to_owned());
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err("server URL must not contain whitespace".to_owned());
    }
    let rest = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .ok_or_else(|| "server URL must start with http:// or https://".to_owned())?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() {
        return Err("server URL must include a host".to_owned());
    }
    Ok(trimmed.trim_end_matches('/').to_owned())
}

fn validate_port(raw: &str) -> Result<u16, String> {
    let trimmed = raw.trim();
    let parsed: u32 = trimmed
        .parse()
        .map_err(|_| format!("invalid port `{trimmed}`: expected an integer in 1..=65535"))?;
    if parsed == 0 || parsed > u32::from(u16::MAX) {
        return Err(format!(
            "port `{parsed}` out of range: must be between 1 and 65535"
        ));
    }
    u16::try_from(parsed).map_err(|_| format!("port `{parsed}` out of range"))
}

#[derive(Debug, Parser)]
#[command(
    name = "inkling",
    version,
    about = "Command-line and MCP interface for inkling",
    after_help = "Reading and saving are each off until you turn them on in inkling's Settings, under AI & MCP."
)]
struct Cli {
    /// Another library than the one inkling opens.
    #[arg(long, env = "INKLING_LIBRARY_DIR", visible_alias = "library-directory")]
    library: Option<PathBuf>,

    /// Optional Inkling backend server base URL (e.g. `http://127.0.0.1:41930`).
    #[arg(long, env = "INKLING_SERVER_URL", value_parser = validate_server_url)]
    server_url: Option<String>,

    /// Optional backend server TCP port (`1..=65535`).
    #[arg(long, env = "INKLING_PORT", value_parser = validate_port)]
    port: Option<u16>,

    #[command(subcommand)]
    command: Command,
}

impl Cli {
    fn configured_endpoint(&self) -> Option<String> {
        if let Some(url) = &self.server_url {
            return Some(url.clone());
        }
        self.port.map(|port| format!("http://127.0.0.1:{port}"))
    }
}

/// What a search or a list is narrowed to.
#[derive(Debug, Args)]
struct NarrowArgs {
    /// Only one kind, such as article or image.
    #[arg(long)]
    kind: Option<String>,
    /// Only what is in one Space, by name or id.
    #[arg(long)]
    space: Option<String>,
    /// Only what was saved on or after this day, like 2026-03-31.
    #[arg(long)]
    since: Option<String>,
    /// Only what was saved up to and including this day.
    #[arg(long)]
    until: Option<String>,
}

impl From<NarrowArgs> for Narrow {
    fn from(args: NarrowArgs) -> Self {
        Self {
            kind: args.kind,
            space: args.space,
            since: args.since,
            until: args.until,
        }
    }
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Print library status summary as JSON.
    Status,
    /// Search items in the library.
    Search {
        query: String,
        #[arg(long, default_value_t = 20)]
        limit: u32,
        #[command(flatten)]
        narrow: NarrowArgs,
    },
    /// The newest saved items.
    List {
        #[arg(long)]
        limit: Option<u32>,
        /// The next page, from the last answer's `next`.
        #[arg(long)]
        cursor: Option<String>,
        #[command(flatten)]
        narrow: NarrowArgs,
    },
    /// Everything about one item.
    Get {
        id: String,
        /// The next part of a long item's text.
        #[arg(long)]
        offset: Option<usize>,
    },
    /// Copy the file an item keeps into this folder.
    File {
        id: String,
        /// Where to write it instead.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Save a link, a file, a note or a quote.
    Add(AddArgs),
    /// List configured Spaces.
    Spaces,
    /// Run an official `rmcp` Model Context Protocol server over stdin/stdout.
    Mcp,
    /// Find out what is wrong with inkling, with your own coding agent.
    Triage(TriageArgs),
}

async fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    let _ = cli.configured_endpoint();
    let paths = LibraryPaths::new(cli.library.unwrap_or_else(default_library_dir));
    // Before the library is opened, which would create or migrate it.
    if let Command::Triage(args) = cli.command {
        return triage(&paths, args).await;
    }
    paths.ensure_dirs()?;
    let db = Arc::new(LibraryDb::open(paths.database()).await?);
    // Uses the search model when the app has already downloaded it.
    let embedder: Arc<dyn Embedder> = Arc::new(NomicEmbedder::new(&paths.models_dir()));
    let server = InklingMcpServer::new(
        Arc::clone(&db),
        Arc::new(paths.clone()),
        Arc::clone(&embedder),
    );
    let refused = |e: rmcp::ErrorData| e.message.into_owned();

    match cli.command {
        Command::Status => print_json(&db.status().await?)?,
        Command::Search {
            query,
            limit,
            narrow,
        } => {
            let found = server.matching(&query, &narrow.into(), Some(limit)).await;
            print_json(&found.map_err(refused)?)?;
        }
        Command::List {
            limit,
            cursor,
            narrow,
        } => {
            let params = ListParams {
                cursor,
                limit,
                narrow: narrow.into(),
            };
            print_answer(server.list(Parameters(params)).await)?;
        }
        Command::Get { id, offset } => {
            let params = GetItemParams {
                id,
                text_offset: offset,
            };
            print_answer(server.get_item(Parameters(params)).await)?;
        }
        Command::File { id, out } => {
            let source = server.item_file(&id).await.map_err(refused)?;
            let written = copy_out(&source, out)?;
            writeln!(io::stdout(), "{}", written.display())?;
        }
        Command::Add(args) => {
            server.require_save().await.map_err(refused)?;
            print_json(&add(&db, &paths, args).await?)?;
        }
        Command::Spaces => {
            server.require_read().await.map_err(refused)?;
            print_json(&db.list_spaces().await?)?;
        }
        Command::Triage(_) => {}
        Command::Mcp => {
            let running = server.serve(rmcp::transport::stdio()).await?;
            let _ = running.waiting().await?;
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    match run(Cli::parse()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr(), "inkling: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_server_urls_and_out_of_bounds_ports() {
        assert!(validate_server_url("").is_err());
        assert!(validate_server_url("   ").is_err());
        assert!(validate_server_url("ftp://example.com").is_err());
        assert!(validate_server_url("https://").is_err());
        assert!(validate_port("0").is_err());
        assert!(validate_port("65536").is_err());
        assert!(validate_port("abc").is_err());

        assert!(
            Cli::try_parse_from([
                "inkling",
                "--library",
                "/tmp/lib",
                "--server-url",
                "",
                "status"
            ])
            .is_err()
        );
        assert!(
            Cli::try_parse_from(["inkling", "--library", "/tmp/lib", "--port", "0", "status"])
                .is_err()
        );
        assert!(
            Cli::try_parse_from([
                "inkling",
                "--library",
                "/tmp/lib",
                "--port",
                "70000",
                "status"
            ])
            .is_err()
        );
    }

    #[test]
    fn accepts_valid_server_url_and_port_bounds() {
        let cli = Cli::try_parse_from([
            "inkling",
            "--library",
            "/tmp/lib",
            "--server-url",
            "http://127.0.0.1:41930/",
            "--port",
            "41930",
            "status",
        ])
        .expect("valid cli");
        assert_eq!(cli.server_url.as_deref(), Some("http://127.0.0.1:41930"));
        assert_eq!(cli.port, Some(41930));
        assert_eq!(
            cli.configured_endpoint().as_deref(),
            Some("http://127.0.0.1:41930")
        );
    }

    #[test]
    fn buffers_pretty_json_output_with_trailing_newline() {
        let mut sink = Vec::new();
        let payload = serde_json::json!({ "items": ["a", "b"], "count": 2 });
        write_pretty_json_buffered(&mut sink, |w| serde_json::to_writer_pretty(w, &payload))
            .expect("buffered write");
        assert!(sink.ends_with(b"\n"));
        let parsed: serde_json::Value = serde_json::from_slice(&sink).expect("valid json");
        assert_eq!(parsed, payload);
    }
}
