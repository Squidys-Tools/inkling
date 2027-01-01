//! MCP server tool handlers and input sanitization helpers.

mod narrow;
mod sanitize;
mod server;

#[cfg(test)]
mod tests;

pub use sanitize::{
    MAX_MCP_BASE64_BYTES, MAX_MCP_ID_BYTES, MAX_MCP_QUERY_BYTES, MAX_MCP_TEXT_BYTES,
    MAX_MCP_TITLE_BYTES, MAX_MCP_URL_BYTES, clamp_tool_limit, sanitize_mcp_error_message,
    validate_tool_input_bytes,
};
pub use server::InklingMcpServer;
