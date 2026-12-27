//! `inkling-command` CLI and official `rmcp` stdio MCP server built with `clap` v4 and `SeaORM`.

use clap::{Parser, Subcommand};
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_mcp::InklingMcpServer;
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput};
use rmcp::ServiceExt;
use std::path::PathBuf;
use std::sync::Arc;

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
    /// Run an official `rmcp` Model Context Protocol server over stdin/stdout.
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
        Command::Mcp => {
            let server = InklingMcpServer::new(Arc::new(db), Arc::new(paths));
            let running = server.serve(rmcp::transport::stdio()).await?;
            let _ = running.waiting().await?;
        }
    }
    Ok(())
}
