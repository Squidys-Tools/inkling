pub mod capture;
pub mod cli;
pub mod gate;
pub mod hotkeys;
pub mod http;
pub mod inbox;
pub mod launcher;
pub mod log;
pub mod tray;

pub const COMPANION_PORT: u16 = 47872;
pub const MAX_JSON_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_HEAD_BYTES: usize = 64 * 1024;
pub const READ_TIMEOUT_MS: u64 = 10_000;
