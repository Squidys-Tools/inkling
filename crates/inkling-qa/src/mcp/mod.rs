//! Free-form pure-Rust `rmcp` MCP server (`inkling-qa mcp`) giving an AI QA agent complete
//! human-like control over a live Inkling session.

mod actor;
pub mod params;
mod server;

pub use server::InklingQaMcp;
