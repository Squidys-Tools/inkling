use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Machine-readable code returned when an uploaded image format is unsupported.
pub const UNSUPPORTED_IMAGE_ERROR: &str = "unsupported-image";

/// User-facing library error surfaced verbatim by the renderer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
#[error("{message}")]
pub struct LibraryError {
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

impl LibraryError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: None,
        }
    }

    pub fn unsupported_image(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: Some(UNSUPPORTED_IMAGE_ERROR.to_owned()),
        }
    }
}

impl From<String> for LibraryError {
    fn from(message: String) -> Self {
        Self::new(message)
    }
}

impl From<&str> for LibraryError {
    fn from(message: &str) -> Self {
        Self::new(message)
    }
}

/// Narrow error category returned to AI tools and CLI clients.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AgentErrorReason {
    ReadOff,
    SaveOff,
    Busy,
    NotFound,
    Failed,
}

/// Error returned on the restricted agent RPC boundary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
#[error("{message}")]
pub struct AgentError {
    pub message: String,
    pub reason: AgentErrorReason,
}

impl AgentError {
    pub fn new(reason: AgentErrorReason, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            reason,
        }
    }
}
