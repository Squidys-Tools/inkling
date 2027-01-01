//! Native `ConnectRPC`, Streamable HTTP MCP (`/mcp`), and strictly contained `/assets/{*path}`
//! HTTP layer split into router/middleware, asset serving, CORS/security headers, and tests.

mod assets;
mod cors;
mod router;
#[cfg(test)]
mod tests;

pub use assets::{MAX_ASSET_KEY_BYTES, is_active_content_type, validate_asset_key};
pub use cors::{is_allowed_cors_origin, is_extension_origin};
pub use router::{
    MAX_CAPTURE_BODY_BYTES, MAX_CONNECT_RPC_BODY_BYTES, MAX_HTTP_BODY_BYTES, MAX_MCP_BODY_BYTES,
    build_router, is_allowed_host, route_body_limit_for_path,
};
