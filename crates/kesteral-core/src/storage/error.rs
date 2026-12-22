use std::io;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("file error: {0}")]
    Io(#[from] io::Error),
    #[error("settings error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("backup error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("spreadsheet error: {0}")]
    Csv(#[from] csv::Error),
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn invalid(message: impl Into<String>) -> Self {
        Error::Invalid(message.into())
    }

    pub(crate) fn gone(what: &str) -> Self {
        Error::Invalid(format!("This {what} no longer exists."))
    }
}
