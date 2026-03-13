use std::path::PathBuf;

use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("not inside a git repository")]
    GitRepoNotFound,
    #[error("failed to query git repository root: {0}")]
    GitCommandFailed(String),
    #[error("lock file is already present: {0}")]
    LockBusy(PathBuf),
    #[error("storage format error: {0}")]
    Storage(String),
    #[error("validation error: {0}")]
    Validation(String),
    #[error("could not parse date '{0}'")]
    ParseDate(String),
    #[error("task selector '{0}' did not match any task")]
    TaskNotFound(String),
    #[error("task selector '{selector}' is ambiguous: {matches:?}")]
    AmbiguousSelector {
        selector: String,
        matches: Vec<String>,
    },
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}
