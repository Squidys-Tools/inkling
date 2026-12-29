//! `inkling-command` CLI and official `rmcp` stdio MCP server built with `clap` v4 and `SeaORM`.

use clap::{Parser, Subcommand};
use inkling_ai::{Embedder, NomicEmbedder};
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_mcp::InklingMcpServer;
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput};
use inkling_search::{SearchOptions, search_library};
use rmcp::ServiceExt;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::sync::Arc;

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

fn write_stdout_pretty_json<F>(serialize: F) -> Result<(), Box<dyn std::error::Error>>
where
    F: FnOnce(&mut BufWriter<io::StdoutLock<'_>>) -> Result<(), serde_json::Error>,
{
    let stdout = io::stdout().lock();
    write_pretty_json_buffered(stdout, serialize)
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
    about = "Command-line and MCP interface for inkling"
)]
struct Cli {
    /// Path to the local inkling library directory.
    #[arg(long, env = "INKLING_LIBRARY_DIR")]
    library: PathBuf,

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

#[derive(Debug, Subcommand)]
enum Command {
    /// Print library status summary as JSON.
    Status,
    /// Search items in the library.
    Search {
        query: String,
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// Save a note or URL into the library.
    Add {
        /// URL to capture; if omitted, saves `text` as a note.
        #[arg(long, value_parser = validate_server_url)]
        url: Option<String>,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        text: Option<String>,
    },
    /// List configured Spaces.
    Spaces,
    /// Run an official `rmcp` Model Context Protocol server over stdin/stdout.
    Mcp,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let _ = cli.configured_endpoint();
    let paths = LibraryPaths::new(&cli.library);
    paths.ensure_dirs()?;
    let db = LibraryDb::open(paths.database()).await?;

    match cli.command {
        Command::Status => {
            let status = db.status().await?;
            write_stdout_pretty_json(|w| serde_json::to_writer_pretty(w, &status))?;
        }
        Command::Search { query, limit } => {
            // Uses the search model when the app has already downloaded it.
            let embedder: Arc<dyn Embedder> = Arc::new(NomicEmbedder::new(&paths.models_dir()));
            let options = SearchOptions {
                limit,
                semantic: true,
                instant: false,
            };
            let hits = search_library(&db, Some(&embedder), &query, &options).await?;
            write_stdout_pretty_json(|w| serde_json::to_writer_pretty(w, &hits))?;
        }
        Command::Add { url, title, text } => {
            let saved = if let Some(source_url) = url {
                db.capture_url(CaptureUrlInput {
                    source_url,
                    capture_source: Some("cli".to_owned()),
                    title,
                })
                .await?
            } else {
                db.create_note(CreateNoteInput {
                    title,
                    body: text.unwrap_or_default(),
                    metadata: None,
                    sample: None,
                })
                .await?
            };
            write_stdout_pretty_json(|w| serde_json::to_writer_pretty(w, &saved))?;
        }
        Command::Spaces => {
            let spaces = db.list_spaces().await?;
            write_stdout_pretty_json(|w| serde_json::to_writer_pretty(w, &spaces))?;
        }
        Command::Mcp => {
            let server = InklingMcpServer::new(
                Arc::new(db),
                Arc::new(paths.clone()),
                Arc::new(NomicEmbedder::new(&paths.models_dir())),
            );
            let running = server.serve(rmcp::transport::stdio()).await?;
            let _ = running.waiting().await?;
        }
    }
    Ok(())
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
