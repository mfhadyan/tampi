use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("not a directory: {0}")]
    NotADirectory(PathBuf),
    #[error("decode failed: {0}")]
    Decode(String),
    #[error("model error: {0}")]
    Model(String),
    #[error("calibration: {0}")]
    Calibration(String),
    #[error("cleanup: {0}")]
    Cleanup(String),
    #[error("cache: {0}")]
    Cache(String),
    #[error("cancelled")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, Error>;
