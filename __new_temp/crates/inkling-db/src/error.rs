use inkling_protocol::LibraryError;
use thiserror::Error;

/// Storage-layer error returned by `LibraryDb` repositories.
#[derive(Debug, Error)]
pub enum DbError {
    #[error("database error: {0}")]
    Orm(#[from] sea_orm::DbErr),
    #[error("json codec error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
}

impl From<DbError> for LibraryError {
    fn from(err: DbError) -> Self {
        Self::new(err.to_string())
    }
}
