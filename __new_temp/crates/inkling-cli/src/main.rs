//! `inkling-command` CLI and stdio MCP server built with `clap` v4 and `SeaORM`.

use clap::{Parser, Subcommand};
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput};
use serde_json::json;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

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

    #[command(subcommand)]
    command: Command,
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
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        text: Option<String>,
    },
    /// List configured Spaces.
    Spaces,
    /// Run a JSON-RPC 2.0 MCP server over stdin/stdout.
    Mcp,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let paths = LibraryPaths::new(&cli.library);
    paths.ensure_dirs()?;
    let db = LibraryDb::open(paths.database()).await?;

    match cli.command {
        Command::Status => {
            println!("{}", serde_json::to_string_pretty(&db.status().await?)?);
        }
        Command::Search { query, limit } => {
            let hits = db.search_text(&query, limit, false).await?;
            println!("{}", serde_json::to_string_pretty(&hits)?);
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
            println!("{}", serde_json::to_string_pretty(&saved)?);
        }
        Command::Spaces => {
            println!(
                "{}",
                serde_json::to_string_pretty(&db.list_spaces().await?)?
            );
        }
        Command::Mcp => run_mcp_stdio(&db).await?,
    }
    Ok(())
}

async fn run_mcp_stdio(db: &LibraryDb) -> Result<(), Box<dyn std::error::Error>> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        let id = req.get("id").cloned().unwrap_or(json!(null));
        let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let result = match method {
            "initialize" => json!({
                "protocolVersion": "2024-11-05",
                "serverInfo": { "name": "inkling", "version": env!("CARGO_PKG_VERSION") },
                "capabilities": { "tools": {} }
            }),
            "tools/list" => json!({
                "tools": [
                    { "name": "search", "description": "Search items in inkling" },
                    { "name": "spaces", "description": "List inkling Spaces" }
                ]
            }),
            "tools/call" => {
                let name = req["params"]["name"].as_str().unwrap_or("");
                match name {
                    "search" => {
                        let q = req["params"]["arguments"]["query"].as_str().unwrap_or("");
                        let hits = db.search_text(q, 20, false).await?;
                        json!({ "content": [{ "type": "text", "text": serde_json::to_string(&hits)? }] })
                    }
                    "spaces" => {
                        let spaces = db.list_spaces().await?;
                        json!({ "content": [{ "type": "text", "text": serde_json::to_string(&spaces)? }] })
                    }
                    _ => {
                        json!({ "isError": true, "content": [{ "type": "text", "text": "unknown tool" }] })
                    }
                }
            }
            _ => json!({}),
        };
        let reply = json!({ "jsonrpc": "2.0", "id": id, "result": result });
        writeln!(stdout, "{}", serde_json::to_string(&reply)?)?;
        stdout.flush()?;
    }
    Ok(())
}
