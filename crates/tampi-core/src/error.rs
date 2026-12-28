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
    /// A move that stopped after some files had moved. `dest` has no trailing separator, so it cannot escape the
    /// closing quote in a shell.
    #[error(
        "cleanup: {cause}; {moved} files were moved before this error; log: {}; undo with: tampi-bench undo \"{}\"",
        .log.display(), .dest.display()
    )]
    Interrupted { cause: String, moved: usize, log: PathBuf, dest: PathBuf },
    #[error("cache: {0}")]
    Cache(String),
    #[error("cancelled")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, Error>;
